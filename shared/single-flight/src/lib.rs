// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::hash::Hash;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

macro_rules! single_flight_events {
    ($($variant:ident => $code:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub enum SingleFlightEvent {
            $($variant),+
        }

        impl SingleFlightEvent {
            pub const ALL: [SingleFlightEvent; [$(stringify!($variant)),+].len()] = [
                $(SingleFlightEvent::$variant),+
            ];

            pub const fn code(self) -> &'static str {
                match self {
                    $(SingleFlightEvent::$variant => $code),+
                }
            }

            const fn index(self) -> usize {
                self as usize
            }
        }
    };
}

single_flight_events! {
    Hit => "hit",
    Miss => "miss",
    CoalescedWait => "coalesced_wait",
    BusyFallback => "busy_fallback",
    InitFailed => "init_failed",
    LeaderPanicked => "leader_panicked",
}

const MAX_WAIT_SATURATION: Duration = Duration::from_secs(31_536_000);

static COUNTS: [AtomicU64; SingleFlightEvent::ALL.len()] =
    [const { AtomicU64::new(0) }; SingleFlightEvent::ALL.len()];

fn record(event: SingleFlightEvent) {
    let counter = &COUNTS[event.index()];
    let mut current = counter.load(Ordering::Relaxed);
    while current != u64::MAX {
        match counter.compare_exchange_weak(
            current,
            current + 1,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_previous) => break,
            Err(actual) => current = actual,
        }
    }
}

pub fn single_flight_count(event: SingleFlightEvent) -> u64 {
    COUNTS[event.index()].load(Ordering::Relaxed)
}

pub fn single_flight_counts() -> [(SingleFlightEvent, u64); SingleFlightEvent::ALL.len()] {
    SingleFlightEvent::ALL.map(|event| (event, single_flight_count(event)))
}

#[derive(Debug)]
pub enum SingleFlightError<E> {
    Init(E),
    WaitTimeout,
    LeaderFailed,
    LeaderPanicked,
}

impl<E> SingleFlightError<E> {
    pub const fn error_kind(&self) -> &'static str {
        match self {
            Self::Init(_error) => "init_failed",
            Self::WaitTimeout => "wait_timeout",
            Self::LeaderFailed => "leader_failed",
            Self::LeaderPanicked => "leader_panicked",
        }
    }
}

struct Flight<V> {
    outcome: Mutex<Option<Result<Arc<V>, ()>>>,
    done: Condvar,
}

impl<V> Flight<V> {
    fn new() -> Self {
        Self {
            outcome: Mutex::new(None),
            done: Condvar::new(),
        }
    }

    fn complete(&self, outcome: Result<Arc<V>, ()>) {
        let mut slot = self.outcome.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = Some(outcome);
        self.done.notify_all();
    }

    fn wait(&self, deadline: Instant) -> Option<Result<Arc<V>, ()>> {
        let mut slot = self.outcome.lock().unwrap_or_else(PoisonError::into_inner);
        while slot.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let remaining = (remaining != Duration::ZERO).then_some(remaining)?;
            let (next, _timeout) = self
                .done
                .wait_timeout(slot, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            slot = next;
        }
        slot.clone()
    }
}

enum Entry<V> {
    InFlight(Arc<Flight<V>>),
    Ready(Weak<V>),
}

pub struct SingleFlight<K, V> {
    entries: Mutex<HashMap<K, Entry<V>>>,
}

impl<K, V> Default for SingleFlight<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> SingleFlight<K, V> {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }

    fn prune(entries: &mut HashMap<K, Entry<V>>) {
        entries.retain(|_key, entry| match entry {
            Entry::InFlight(_flight) => true,
            Entry::Ready(value) => value.strong_count() > 0,
        });
    }
}

enum Claim<V> {
    Ready(Arc<V>),
    Wait(Arc<Flight<V>>),
    Lead(Arc<Flight<V>>),
}

enum Waited<V> {
    Ready(Arc<V>),
    Failed,
    TimedOut,
}

impl<K, V> SingleFlight<K, V>
where
    K: Clone + Eq + Hash,
{
    pub fn entry_count(&self) -> usize {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut entries);
        entries.len()
    }

    pub fn get_or_init<E, F>(
        &self,
        key: K,
        wait_timeout: Duration,
        init: F,
    ) -> Result<Arc<V>, SingleFlightError<E>>
    where
        F: FnOnce() -> Result<Arc<V>, E>,
    {
        let now = Instant::now();
        let deadline = now
            .checked_add(wait_timeout)
            .unwrap_or(now + MAX_WAIT_SATURATION);
        let mut init = Some(init);
        let mut failed_waits = 0_u32;
        std::iter::repeat_with(|| self.step(&key, deadline, &mut init, &mut failed_waits))
            .find_map(|result| result)
            .unwrap_or(Err(SingleFlightError::LeaderFailed))
    }

    fn step<E, F>(
        &self,
        key: &K,
        deadline: Instant,
        init: &mut Option<F>,
        failed_waits: &mut u32,
    ) -> Option<Result<Arc<V>, SingleFlightError<E>>>
    where
        F: FnOnce() -> Result<Arc<V>, E>,
    {
        match self.claim(key) {
            Claim::Ready(value) => Some(Ok(value)),
            Claim::Wait(flight) => self.after_wait(&flight, deadline, failed_waits),
            Claim::Lead(flight) => Some(self.lead(key, &flight, init)),
        }
    }

    fn after_wait<E>(
        &self,
        flight: &Flight<V>,
        deadline: Instant,
        failed_waits: &mut u32,
    ) -> Option<Result<Arc<V>, SingleFlightError<E>>> {
        match self.wait_for(flight, deadline) {
            Waited::Ready(value) => Some(Ok(value)),
            Waited::TimedOut => Some(Err(SingleFlightError::WaitTimeout)),
            Waited::Failed => {
                *failed_waits += 1;
                (*failed_waits > 1).then_some(Err(SingleFlightError::LeaderFailed))
            }
        }
    }

    fn claim(&self, key: &K) -> Claim<V> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut entries);
        if let Some(Entry::Ready(value)) = entries.get(key)
            && let Some(value) = value.upgrade()
        {
            record(SingleFlightEvent::Hit);
            return Claim::Ready(value);
        }
        if let Some(Entry::InFlight(flight)) = entries.get(key) {
            return Claim::Wait(Arc::clone(flight));
        }
        let flight = Arc::new(Flight::new());
        entries.insert(key.clone(), Entry::InFlight(Arc::clone(&flight)));
        Claim::Lead(flight)
    }

    fn wait_for(&self, flight: &Flight<V>, deadline: Instant) -> Waited<V> {
        record(SingleFlightEvent::CoalescedWait);
        match flight.wait(deadline) {
            None => {
                record(SingleFlightEvent::BusyFallback);
                Waited::TimedOut
            }
            Some(Ok(value)) => Waited::Ready(value),
            Some(Err(())) => Waited::Failed,
        }
    }

    fn lead<E, F>(
        &self,
        key: &K,
        flight: &Arc<Flight<V>>,
        init: &mut Option<F>,
    ) -> Result<Arc<V>, SingleFlightError<E>>
    where
        F: FnOnce() -> Result<Arc<V>, E>,
    {
        record(SingleFlightEvent::Miss);
        let Some(run) = init.take() else {
            self.finish(key, flight, Err(()));
            return Err(SingleFlightError::LeaderFailed);
        };
        match catch_unwind(AssertUnwindSafe(run)) {
            Ok(Ok(value)) => {
                self.finish(key, flight, Ok(Arc::clone(&value)));
                Ok(value)
            }
            Ok(Err(error)) => {
                record(SingleFlightEvent::InitFailed);
                self.finish(key, flight, Err(()));
                Err(SingleFlightError::Init(error))
            }
            Err(_panic) => {
                record(SingleFlightEvent::LeaderPanicked);
                self.finish(key, flight, Err(()));
                Err(SingleFlightError::LeaderPanicked)
            }
        }
    }

    fn finish(&self, key: &K, flight: &Arc<Flight<V>>, outcome: Result<Arc<V>, ()>) {
        self.publish(key, flight, &outcome);
        flight.complete(outcome);
    }

    fn publish(&self, key: &K, flight: &Arc<Flight<V>>, outcome: &Result<Arc<V>, ()>) {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let ours = matches!(
            entries.get(key),
            Some(Entry::InFlight(existing)) if Arc::ptr_eq(existing, flight)
        );
        if ours {
            Self::store(&mut entries, key, outcome);
        }
    }

    fn store(entries: &mut HashMap<K, Entry<V>>, key: &K, outcome: &Result<Arc<V>, ()>) {
        match outcome {
            Ok(value) => {
                entries.insert(key.clone(), Entry::Ready(Arc::downgrade(value)));
            }
            Err(()) => {
                entries.remove(key);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/shared/single-flight/src/lib.rs"]
mod tests;
