// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Per-request clocks start at dispatch, excluding time queued for admission.
use axlauncher_network_spi::Estimate;
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex, PoisonError, Weak,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::Duration;
use tokio::time::{Instant, sleep};

const MIN_SAMPLES: usize = 4;

#[derive(Default)]
pub(crate) struct Rates {
    active: Mutex<Vec<Weak<AtomicU64>>>,
    completed: Mutex<VecDeque<(Instant, u64)>>,
}
impl Rates {
    fn register(&self) -> Arc<AtomicU64> {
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

    fn median(&self) -> Option<f64> {
        let mut rates: Vec<_> = self
            .active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(Weak::upgrade)
            .map(|v| v.load(Relaxed))
            .filter(|v| *v > 0)
            .collect();
        if rates.len() < MIN_SAMPLES {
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
        rates.sort_unstable();
        let i = rates.len() / 2;
        Some((rates[i] as f64 + rates[(rates.len() - 1) / 2] as f64) * 0.5)
    }
}
const TICK: Duration = Duration::from_millis(250);
const WINDOW: Duration = Duration::from_secs(3);

struct RateThresholds {
    early: f64,
    sustained: f64,
}

impl RateThresholds {
    fn new(median: Option<f64>, estimate: Estimate, tail: bool) -> Self {
        let fraction = if tail { 0.5 } else { 0.25 };
        // A busy link can give every transfer less than the standalone thresholds.
        match median {
            Some(rate) => Self {
                early: (rate * fraction).min(32. * 1024.),
                sustained: rate * fraction,
            },
            None => Self {
                early: 32. * 1024.,
                sustained: (estimate.bytes_per_second.unwrap_or_default() * fraction)
                    .max(16. * 1024.),
            },
        }
    }
}

#[derive(Default)]
pub(crate) struct Signal {
    pub(crate) probing: bool,
    pub(crate) ranged: std::sync::atomic::AtomicBool,
    pub(crate) generation: std::sync::OnceLock<u64>,
    start: std::sync::OnceLock<Instant>,
    headers: std::sync::OnceLock<Instant>,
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
    pub(crate) fn has_headers(&self) -> bool {
        self.headers.get().is_some()
    }
    pub(crate) fn sent(&self) {
        self.start.get_or_init(Instant::now);
    }
    pub(crate) fn received(&self) {
        self.headers.get_or_init(Instant::now);
    }
}
pub(crate) async fn slow(
    signal: &Signal,
    estimate: Estimate,
    size: Option<u64>,
    rates: &Rates,
    endgame: impl Fn() -> bool,
) -> bool {
    let cold = estimate.empirical && estimate.ttfb.is_none();
    let limit = estimate.ttfb.map_or(
        if cold {
            Duration::from_millis(250)
        } else {
            Duration::from_secs(2)
        },
        |t| (t * 3).clamp(Duration::from_millis(1500), Duration::from_secs(6)),
    );
    let mut detector = Detector::default();
    let sample = rates.register();
    loop {
        sleep(if cold && signal.headers.get().is_none() {
            limit
        } else {
            TICK
        })
        .await;
        let Some(start) = signal.start.get() else {
            continue;
        };
        let tail = endgame();
        let threshold = if tail && !cold {
            (limit / 2).max(Duration::from_secs(1))
        } else {
            limit
        };
        if signal.headers.get().is_none() && start.elapsed() >= threshold {
            return cold;
        }
        let Some(headers) = signal.headers.get() else {
            continue;
        };
        if detector.slow(
            *headers,
            signal.bytes.load(Relaxed),
            size,
            RateThresholds::new(rates.median(), estimate, tail),
            &sample,
            tail,
        ) {
            return false;
        }
    }
}
#[derive(Default)]
struct Detector {
    history: VecDeque<(Instant, u64)>,
    progress: Option<Instant>,
    below: Option<Instant>,
}
impl Detector {
    fn slow(
        &mut self,
        headers: Instant,
        bytes: u64,
        size: Option<u64>,
        thresholds: RateThresholds,
        sample: &AtomicU64,
        tail: bool,
    ) -> bool {
        let now = Instant::now();
        if self.history.back().map_or(0, |v| v.1) != bytes {
            self.progress = Some(now);
        }
        if now.duration_since(self.progress.unwrap_or(headers))
            >= Duration::from_millis(if tail { 750 } else { 1250 })
        {
            return true;
        }
        let elapsed = now.duration_since(headers);
        if elapsed >= Duration::from_secs(1)
            && bytes as f64 / elapsed.as_secs_f64() < thresholds.early
            && size.is_some_and(|n| n.saturating_sub(bytes) > 128 * 1024)
        {
            return true;
        }
        self.history.push_back((now, bytes));
        while self
            .history
            .get(1)
            .is_some_and(|v| now.duration_since(v.0) >= WINDOW)
        {
            self.history.pop_front();
        }
        let (then, old) = self.history[0];
        let rate =
            bytes.saturating_sub(old) as f64 / now.duration_since(then).as_secs_f64().max(0.001);
        sample.store(rate as u64, Relaxed);
        if now.duration_since(then) < WINDOW || rate >= thresholds.sustained {
            self.below = None;
            return false;
        }
        now.duration_since(*self.below.get_or_insert(now)) >= WINDOW
            && size.is_none_or(|n| n.saturating_sub(bytes) as f64 > 4. * rate)
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/watch.rs"]
mod tests;
