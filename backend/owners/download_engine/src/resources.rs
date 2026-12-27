// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::hash::Hash;
use std::num::{NonZeroU64, NonZeroUsize};
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::Duration;

use tokio::sync::{Mutex as AsyncMutex, Notify, watch};
use tokio::time::Instant;

pub(crate) const BUFFER_BYTES: usize = 64 * 1024;

#[derive(Clone)]
pub(crate) struct Quota(Arc<QuotaState>, usize);

struct QuotaState {
    active: Mutex<usize>,
    queue: AsyncMutex<()>,
    changed: Notify,
    capacity: Option<Arc<Notify>>,
}

impl QuotaState {
    fn new(capacity: Option<Arc<Notify>>) -> Self {
        Self {
            capacity,
            active: Mutex::new(0),
            queue: AsyncMutex::new(()),
            changed: Notify::new(),
        }
    }
}

impl Quota {
    pub(crate) fn new(limit: NonZeroUsize) -> Self {
        Self(Arc::new(QuotaState::new(None)), limit.get())
    }

    pub(crate) async fn acquire(&self) -> Lease {
        self.acquire_capped(|| None).await
    }

    pub(crate) async fn acquire_capped(
        &self,
        limit: impl Fn() -> Option<(usize, Duration)>,
    ) -> Lease {
        let _position = self.0.queue.lock().await;
        let mut cap = limit();
        while !self.try_acquire(cap.map_or(self.1, |(width, _)| width)) {
            self.wait_for_capacity(cap).await;
            cap = limit();
        }
        Lease(self.clone())
    }

    async fn wait_for_capacity(&self, cap: Option<(usize, Duration)>) {
        let released = self.0.changed.notified();
        let Some((_, remaining)) = cap.filter(|(width, _)| *width < self.1) else {
            return released.await;
        };
        // A long response can outlive the cap. Recheck on expiry in case
        // another throttle extended the original wait.
        tokio::select! {
            () = released => {}
            () = tokio::time::sleep(remaining) => {}
        }
    }

    /// Takes a free slot without waiting behind queued callers.
    pub(crate) fn try_lease(&self) -> Option<Lease> {
        self.try_acquire(self.1).then(|| Lease(self.clone()))
    }

    pub(crate) fn active(&self) -> usize {
        *self
            .0
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub(crate) fn full(&self) -> bool {
        self.active() >= self.1
    }
    fn try_acquire(&self, limit: usize) -> bool {
        let mut active = self.0.active.lock().expect("connection quota lock");
        if *active >= self.1.min(limit) {
            return false;
        }
        *active += 1;
        true
    }
}

/// One engine-wide quota for whole files, small objects and range tails.
pub(crate) struct Hedges {
    slots: Quota,
    won: AtomicU64,
}

impl Default for Hedges {
    fn default() -> Self {
        Self {
            slots: Quota::new(NonZeroUsize::new(8).unwrap_or(NonZeroUsize::MIN)),
            won: AtomicU64::new(0),
        }
    }
}

impl Hedges {
    pub(crate) fn try_lease(&self) -> Option<Lease> {
        self.slots.try_lease()
    }

    pub(crate) fn record_win(&self) {
        self.won.fetch_add(1, Relaxed);
    }

    pub(crate) fn counts(&self) -> (usize, u64) {
        (self.slots.active(), self.won.load(Relaxed))
    }
}

pub(crate) struct Lease(Quota);

impl Drop for Lease {
    fn drop(&mut self) {
        *self.0.0.active.lock().expect("connection quota lock") -= 1;
        self.0.0.changed.notify_one();
        if let Some(capacity) = &self.0.0.capacity {
            capacity.notify_waiters();
        }
    }
}

pub(crate) struct Shared<Key, Value>(Mutex<HashMap<Key, Weak<Value>>>);

impl<Key, Value> Default for Shared<Key, Value> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<Key: Eq + Hash, Value> Shared<Key, Value> {
    pub(crate) fn get(&self, key: Key, init: impl FnOnce() -> Value) -> Arc<Value> {
        let mut entries = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(value) = entries.get(&key).and_then(Weak::upgrade) {
            return value;
        }
        // Amortize scanning a batch of distinct keys.
        if entries.len().is_multiple_of(256) {
            entries.retain(|_, value| value.strong_count() != 0);
        }
        let value = Arc::new(init());
        entries.insert(key, Arc::downgrade(&value));
        value
    }
}

#[derive(Default)]
pub(crate) struct Quotas<Key>(Shared<Key, QuotaState>, Arc<Notify>);

impl<Key: Eq + Hash> Quotas<Key> {
    pub(crate) fn capacity_changed(&self) -> impl Future<Output = ()> + '_ {
        self.1.notified()
    }

    pub(crate) fn for_key(&self, key: Key, limit: NonZeroUsize) -> Quota {
        let state = self.0.get(key, || QuotaState::new(Some(self.1.clone())));
        Quota(state, limit.get())
    }
}

pub(crate) struct Bandwidth {
    changed: watch::Sender<()>,
    bucket: Mutex<Bucket>,
    queue: AsyncMutex<()>,
}

struct Bucket {
    rate: Option<NonZeroU64>,
    tokens: f64,
    updated: Instant,
}

impl Bandwidth {
    pub(crate) fn new(rate: Option<NonZeroU64>) -> Self {
        Self {
            changed: watch::Sender::new(()),
            bucket: Mutex::new(Bucket {
                rate,
                tokens: 0.0,
                updated: Instant::now(),
            }),
            queue: AsyncMutex::new(()),
        }
    }

    pub(crate) fn set_limit(&self, rate: Option<NonZeroU64>) {
        let mut bucket = self.bucket.lock().expect("bandwidth lock");
        if bucket.rate != rate {
            bucket.refill();
            bucket.rate = rate;
            bucket.updated = Instant::now();
            self.changed.send_replace(());
        }
    }

    /// Whether a shared cap currently slows transfers down.
    pub(crate) fn is_limited(&self) -> bool {
        self.bucket.lock().expect("bandwidth lock").rate.is_some()
    }

    pub(crate) async fn acquire(&self, count: usize) {
        let _position = self.queue.lock().await;
        let mut changed = self.changed.subscribe();
        while let Some(delay) = self.delay(count) {
            let timer = std::pin::pin!(tokio::time::sleep(delay));
            let update = std::pin::pin!(changed.changed());
            let _ = futures::future::select(timer, update).await;
        }
    }

    fn delay(&self, count: usize) -> Option<Duration> {
        self.bucket.lock().expect("bandwidth lock").charge(count)
    }
}

impl Bucket {
    fn refill(&mut self) {
        let now = Instant::now();
        if let Some(rate) = self.rate {
            let rate = rate.get() as f64;
            self.tokens = (self.tokens + (now - self.updated).as_secs_f64() * rate)
                .min(rate.max(BUFFER_BYTES as f64));
        }
        self.updated = now;
    }

    fn charge(&mut self, count: usize) -> Option<Duration> {
        let rate = self.rate?.get() as f64;
        self.refill();
        if self.tokens >= count as f64 {
            self.tokens -= count as f64;
            return None;
        }
        Some(Duration::from_secs_f64((count as f64 - self.tokens) / rate))
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/resources.rs"]
mod tests;
