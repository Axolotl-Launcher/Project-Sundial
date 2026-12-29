// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
//! Slow-transfer detection for a single request.
use axlauncher_network_spi::Estimate;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use tokio::time::{Instant, sleep};

use crate::watch::{
    COLD_SLOW_LIMIT, EARLY_RATE_WINDOW, Rates, SLOW_LIMIT_MAX, SLOW_LIMIT_MIN, STALL_GRACE, Signal,
    TAIL_STALL_GRACE, TICK, WARM_SLOW_LIMIT, WINDOW,
};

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
            COLD_SLOW_LIMIT
        } else {
            WARM_SLOW_LIMIT
        },
        |t| (t * 3).clamp(SLOW_LIMIT_MIN, SLOW_LIMIT_MAX),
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
        let grace = if tail { TAIL_STALL_GRACE } else { STALL_GRACE };
        if now.duration_since(self.progress.unwrap_or(headers)) >= grace {
            return true;
        }
        let elapsed = now.duration_since(headers);
        if elapsed >= EARLY_RATE_WINDOW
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
