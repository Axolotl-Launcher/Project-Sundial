// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Per-request clocks start at dispatch, excluding time queued for admission.
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex, PoisonError, Weak,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::Duration;
use tokio::time::{Instant, sleep};

/// Polling interval of the lag watchdog.
const LAG_POLL_INTERVAL: std::time::Duration = Duration::from_millis(200);
/// Window watched while a connection is opening.
const LAG_OPENING_WINDOW: std::time::Duration = Duration::from_millis(550);
/// Window watched while a transfer is active.
const LAG_ACTIVE_WINDOW: std::time::Duration = Duration::from_millis(1500);
/// Stall window watched by the lag watchdog.
const LAG_STALL_WINDOW: std::time::Duration = Duration::from_millis(500);
/// Window watched while a connection is closing.
const LAG_CLOSING_WINDOW: std::time::Duration = Duration::from_millis(1100);
/// Window watched when a transfer falls behind.
const LAG_BEHIND_WINDOW: std::time::Duration = Duration::from_millis(500);
/// Window for the recent transfer rate estimate.
const RECENT_RATE_WINDOW: std::time::Duration = Duration::from_millis(190);
/// Window waited for response headers.
const HEADER_WAIT_WINDOW: std::time::Duration = Duration::from_millis(900);
/// Slow-connection limit for a cold transfer.
pub(crate) const COLD_SLOW_LIMIT: std::time::Duration = Duration::from_millis(250);
/// Slow-connection limit for a warm transfer.
pub(crate) const WARM_SLOW_LIMIT: std::time::Duration = Duration::from_secs(2);
/// Lower bound of the adaptive slow limit.
pub(crate) const SLOW_LIMIT_MIN: std::time::Duration = Duration::from_millis(1500);
/// Upper bound of the adaptive slow limit.
pub(crate) const SLOW_LIMIT_MAX: std::time::Duration = Duration::from_secs(6);
/// Window for the early transfer rate estimate.
pub(crate) const EARLY_RATE_WINDOW: std::time::Duration = Duration::from_secs(1);
/// Time without progress before a transfer counts as stalled.
pub(crate) const STALL_GRACE: std::time::Duration = Duration::from_millis(1250);
/// Time without progress before the tail of a transfer counts as stalled.
pub(crate) const TAIL_STALL_GRACE: std::time::Duration = Duration::from_millis(750);

pub(crate) const MIN_SAMPLES: usize = 4;

#[derive(Default)]
pub(crate) struct Rates {
    active: Mutex<Vec<Weak<AtomicU64>>>,
    completed: Mutex<VecDeque<(Instant, u64)>>,
}
impl Rates {
    pub(crate) fn register(&self) -> Arc<AtomicU64> {
        let rate = Arc::new(AtomicU64::new(0));
        let mut all = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|v| v.strong_count() != 0);
        all.push(Arc::downgrade(&rate));
        rate
    }

    pub(crate) fn completed(&self, bytes: u64, active: Duration) {
        if bytes < 256 * 1024 || active.is_zero() {
            return;
        }
        // Fast peers can finish before the first live rate sample.
        let mut recent = self
            .completed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if recent.len() == MIN_SAMPLES {
            recent.pop_front();
        }
        recent.push_back((Instant::now(), (bytes as f64 / active.as_secs_f64()) as u64));
    }

    pub(crate) fn fast_peer(&self) -> bool {
        self.completed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|(at, rate)| at.elapsed() < WINDOW && *rate >= 128 * 1024)
    }

    fn other_rate(&self, own: &Arc<AtomicU64>) -> Option<f64> {
        self.sample_median(Some(own), 0)
    }

    pub(crate) fn median(&self) -> Option<f64> {
        self.sample_median(None, MIN_SAMPLES)
    }

    fn sample_median(&self, exclude: Option<&Arc<AtomicU64>>, min_active: usize) -> Option<f64> {
        let mut rates: Vec<_> = self
            .active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|v| exclude.is_none_or(|own| !Arc::ptr_eq(v, own)))
            .map(|v| v.load(Relaxed))
            .filter(|v| *v > 0)
            .collect();
        if rates.len() < min_active {
            return None;
        }
        let recent = self
            .completed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        rates.extend(
            recent
                .iter()
                .filter(|(at, _)| at.elapsed() < WINDOW)
                .map(|&(_, rate)| rate),
        );
        drop(recent);
        if rates.len() < 2 {
            return None;
        }
        rates.sort_unstable();
        let i = rates.len() / 2;
        Some((rates[i] as f64 + rates[(rates.len() - 1) / 2] as f64) * 0.5)
    }
}

pub(crate) async fn lagging(
    rates: &Rates,
    signal: &Signal,
    remaining: impl Fn() -> u64,
    closing: impl Fn() -> bool,
    same_source: bool,
) {
    let own = rates.register();
    let mut samples = VecDeque::new();
    let mut windows = 0;
    let mut trickle = false;
    loop {
        sleep(LAG_POLL_INTERVAL).await;
        if signal.waiting_for_headers() && rates.fast_peer() {
            return;
        }
        let Some(headers) = signal.headers.get() else {
            continue;
        };
        let bytes = signal.bytes.load(Relaxed);
        let Some((elapsed, rate)) = recent_rate(&mut samples, bytes) else {
            continue;
        };
        own.store(rate as u64, Relaxed);
        let left = remaining() as f64;
        let age = headers.elapsed();
        // A fast prefix can hide a slow last chunk in the lifetime average.
        // Confirm the slowdown twice and only when queued work has drained.
        let other = rates.other_rate(&own);
        let recent_slowdown =
            closing() && elapsed >= LAG_OPENING_WINDOW && trickling(bytes, age, rate, left, other);
        if recent_slowdown && trickle {
            return;
        }
        trickle = recent_slowdown;
        // Warm connections can briefly outrun new ones on a shared path.
        // Keep sampling a moving same-source request until it really slows.
        let warming = age < LAG_ACTIVE_WINDOW && bytes as f64 >= age.as_secs_f64() * 32. * 1024.;
        if same_source && (signal.moving() || warming) {
            windows = 0;
            continue;
        }
        if age >= LAG_STALL_WINDOW
            && left > 128. * 1024.
            && bytes as f64 / age.as_secs_f64() < 32. * 1024.
            && other.is_none_or(|peer| peer > 128. * 1024.)
        {
            return;
        }
        if closing()
            && age >= LAG_CLOSING_WINDOW
            && left > 96. * 1024.
            && rate < 128. * 1024.
            && left / rate.max(1.) > 1.2
        {
            return;
        }
        let behind =
            age >= LAG_BEHIND_WINDOW && other.is_some_and(|peer| can_save_time(left, rate, peer));
        windows = if behind { windows + 1 } else { 0 };
        if windows >= 2 {
            return;
        }
    }
}

fn recent_rate(samples: &mut VecDeque<(Instant, u64)>, bytes: u64) -> Option<(Duration, f64)> {
    let now = Instant::now();
    samples.push_back((now, bytes));
    if samples.len() > 4 {
        samples.pop_front();
    }
    let (at, earlier) = samples[0];
    let elapsed = now.saturating_duration_since(at);
    if elapsed < RECENT_RATE_WINDOW {
        return None;
    }
    let rate = bytes.saturating_sub(earlier) as f64 / elapsed.as_secs_f64();
    Some((elapsed, rate))
}

fn trickling(bytes: u64, age: Duration, rate: f64, left: f64, other: Option<f64>) -> bool {
    if bytes < 96 * 1024 || rate <= 0. || left <= 1.5 * rate {
        return false;
    }
    let average = bytes as f64 / age.as_secs_f64();
    if rate < 64. * 1024. {
        return other.is_some_and(|peer| peer > 2. * rate) || average > 2. * rate;
    }
    // A fast prefix can also collapse to a rate above the absolute floor.
    // Require both a large drop and independent evidence of a faster path.
    bytes >= 512 * 1024
        && left > 3. * rate
        && average > 4. * rate
        && other.is_some_and(|peer| can_save_time(left, rate, peer))
}

fn can_save_time(left: f64, rate: f64, peer: f64) -> bool {
    left > 128. * 1024.
        && peer >= 128. * 1024.
        && rate * 3. < peer
        && left / rate.max(1.) - left / peer > 0.65
}

pub(crate) const TICK: Duration = Duration::from_millis(250);
pub(crate) const WINDOW: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(crate) struct Signal {
    pub(crate) probing: bool,
    pub(crate) ranged: std::sync::atomic::AtomicBool,
    pub(crate) queued: std::sync::atomic::AtomicBool,
    pub(crate) generation: std::sync::OnceLock<u64>,
    pub(crate) start: std::sync::OnceLock<Instant>,
    pub(crate) headers: std::sync::OnceLock<Instant>,
    pub(crate) bytes: AtomicU64,
}
impl Signal {
    pub(crate) fn new(probing: bool) -> Self {
        Self {
            probing,
            ..Self::default()
        }
    }
    pub(crate) fn dispatched(&self) -> bool {
        self.generation.get().is_some()
    }
    fn waiting_for_headers(&self) -> bool {
        self.headers.get().is_none()
            && self
                .start
                .get()
                .is_some_and(|at| at.elapsed() >= HEADER_WAIT_WINDOW)
    }
    pub(crate) fn header_time(&self) -> Option<Duration> {
        Some(
            self.headers
                .get()?
                .saturating_duration_since(*self.start.get()?),
        )
    }
    pub(crate) fn moving(&self) -> bool {
        let bytes = self.bytes.load(Relaxed);
        self.headers.get().is_some_and(|at| {
            bytes >= 96 * 1024 && bytes as f64 >= 64. * 1024. * at.elapsed().as_secs_f64()
        })
    }
    pub(crate) fn has_headers(&self) -> bool {
        self.headers.get().is_some()
    }
    pub(crate) fn sent(&self) {
        self.start.get_or_init(Instant::now);
    }
    pub(crate) fn sent_at(&self) -> Option<Instant> {
        self.start.get().copied()
    }
    pub(crate) fn received(&self) {
        self.headers.get_or_init(Instant::now);
    }
}
#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/watch.rs"]
mod tests;
