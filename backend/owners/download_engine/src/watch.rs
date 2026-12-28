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

pub(crate) const MIN_SAMPLES: usize = 4;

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

    fn median(&self) -> Option<f64> {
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
        sleep(Duration::from_millis(200)).await;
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
        let recent_slowdown = closing()
            && elapsed >= Duration::from_millis(550)
            && trickling(bytes, age, rate, left, other);
        if recent_slowdown && trickle {
            return;
        }
        trickle = recent_slowdown;
        // Warm connections can briefly outrun new ones on a shared path.
        // Keep sampling a moving same-source request until it really slows.
        let warming =
            age < Duration::from_millis(1500) && bytes as f64 >= age.as_secs_f64() * 32. * 1024.;
        if same_source && (signal.moving() || warming) {
            windows = 0;
            continue;
        }
        if age >= Duration::from_millis(500)
            && left > 128. * 1024.
            && bytes as f64 / age.as_secs_f64() < 32. * 1024.
            && other.is_none_or(|peer| peer > 128. * 1024.)
        {
            return;
        }
        if closing()
            && age >= Duration::from_millis(1100)
            && left > 96. * 1024.
            && rate < 128. * 1024.
            && left / rate.max(1.) > 1.2
        {
            return;
        }
        let behind = age >= Duration::from_millis(500)
            && other.is_some_and(|peer| can_save_time(left, rate, peer));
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
    if elapsed < Duration::from_millis(190) {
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
    pub(crate) queued: std::sync::atomic::AtomicBool,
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
    fn waiting_for_headers(&self) -> bool {
        self.headers.get().is_none()
            && self
                .start
                .get()
                .is_some_and(|at| at.elapsed() >= Duration::from_millis(900))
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
            // The first range still has to establish the connection. Give
            // it one more tick before duplicating it on an unmeasured path.
            let first = estimate.ttfb.is_none() && signal.ranged.load(Relaxed);
            (limit / 2).max(TICK * (4 + u32::from(first)))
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
