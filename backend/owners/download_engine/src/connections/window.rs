// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::NonZeroU64;
use tokio::time::{Duration, Instant};

// Numeric protocol constants for the shared download window.
pub(crate) const WINDOW_INITIAL: usize = 32; // Initial window slots.
pub(crate) const ASSET_FLOOR: usize = 64; // Slow-start asset window floor.
pub(crate) const FREEZE_BYTES_PER_SLOT: u64 = 256 * 1024; // Speed-limit bytes/s per frozen slot.
pub(crate) const FREEZE_MIN: usize = 4; // Smallest speed-limited window.
pub(crate) const FREEZE_MAX: usize = 64; // Largest speed-limited window.
pub(crate) const ASSET_TINY_INTERVAL: Duration = Duration::from_millis(250); // Asset slow-start interval.
pub(crate) const TINY_COMPLETION_THRESHOLD: usize = 32; // Tiny completions needed for the asset interval.
pub(crate) const EVALUATION_INTERVAL: Duration = Duration::from_secs(1); // Default evaluation interval.
pub(crate) const FAILURE_MIN: usize = 3; // Failures that always shrink the window.
pub(crate) const FAILURE_DIVISOR: usize = 20; // One tolerated failure per 20 completed files.
pub(crate) const SHRINK_NUMERATOR: usize = 7; // Shrink keeps 7/10 of the window.
pub(crate) const SHRINK_DENOMINATOR: usize = 10; // Shrink divisor.
pub(crate) const SHRINK_FLOOR: usize = 8; // Smallest shrunk window.
pub(crate) const SHRINK_HOLD: Duration = Duration::from_secs(3); // Pause after shrinking.
pub(crate) const GROWTH_THRESHOLD: f64 = 1.20; // Rate gain that keeps slow start.
pub(crate) const REVERT_THRESHOLD: f64 = 1.05; // Gain below which a trial reverts.
pub(crate) const REVERT_HOLD: Duration = Duration::from_secs(5); // Pause after reverting.
pub(crate) const GROWTH_DIVISOR: usize = 8; // Steady growth step is 1/8 of the window.
pub(crate) const GROWTH_MIN_STEP: usize = 4; // Smallest growth step.
pub(crate) const BATCH_EXPAND_DIVISOR: usize = 2; // Expand after 1/2 window of tiny completions.
pub(crate) const TINY_SHARE_FACTOR: usize = 2; // Tiny completions dominate when twice their count reaches completed.
pub(crate) const BUSY_NUMERATOR: usize = 9; // Busy when active slots reach 9/10 of the window.
pub(crate) const BUSY_DENOMINATOR: usize = 10; // Busy denominator.

pub(crate) struct Window {
    pub cap: usize,
    pub size: usize,
    frozen: Option<usize>,
    start: Instant,
    hold: Instant,
    previous: Option<(bool, f64)>,
    increased_from: Option<usize>,
    slow_start: bool,
    completed: usize,
    batch_successes: usize,
    tiny: usize,
    failures: usize,
    asset_failure: Option<url::Origin>,
    isolated_failures: usize,
    saturated: bool,
    assets: bool,
    bytes: u64,
}

impl Window {
    pub fn new(cap: usize) -> Self {
        let now = Instant::now();
        Self {
            cap,
            size: cap.min(WINDOW_INITIAL),
            frozen: None,
            start: now,
            hold: now,
            previous: None,
            increased_from: None,
            slow_start: true,
            completed: 0,
            batch_successes: 0,
            tiny: 0,
            failures: 0,
            asset_failure: None,
            isolated_failures: 0,
            saturated: false,
            assets: false,
            bytes: 0,
        }
    }
    pub fn set_cap(&mut self, cap: usize) {
        let desired = if self.size == self.cap {
            cap.min(WINDOW_INITIAL).max(self.size)
        } else {
            self.size
        };
        self.size = self.frozen.unwrap_or(desired).min(cap);
        self.cap = cap;
    }
    pub fn set_rate(&mut self, rate: Option<NonZeroU64>) {
        let freeze = rate.map(|r| {
            (r.get() / FREEZE_BYTES_PER_SLOT).clamp(FREEZE_MIN as u64, FREEZE_MAX as u64) as usize
        });
        if self.frozen != freeze {
            *self = Self::new(self.cap);
            self.frozen = freeze;
            self.size = freeze.unwrap_or(self.size).min(self.cap);
        }
    }
    pub fn record_bytes(&mut self, count: u64) {
        self.bytes += count;
    }
    pub fn record_complete(&mut self, tiny: bool) {
        self.completed += 1;
        self.tiny += usize::from(tiny);
        let can_expand = tiny
            && self.assets
            && self.slow_start
            && self.saturated
            && self.frozen.is_none()
            && self.size < self.cap
            && self.failures == 0
            && self.asset_failure.is_none()
            && Instant::now() >= self.hold;
        if !can_expand {
            return;
        }
        self.batch_successes += 1;
        if self.batch_successes >= self.size.div_ceil(BATCH_EXPAND_DIVISOR) {
            self.batch_successes = 0;
            self.increased_from = Some(self.size);
            self.size = self.size.saturating_mul(2).min(self.cap);
            self.saturated = false;
        }
    }
    pub fn begin_assets(&mut self) -> bool {
        if self.assets || self.frozen.is_some() || !self.slow_start {
            return false;
        }
        self.assets = true;
        self.size = self.size.max(ASSET_FLOOR).min(self.cap);
        self.start = Instant::now();
        self.previous = None;
        self.increased_from = None;
        true
    }
    pub fn note_saturation(&mut self) {
        self.saturated = true;
    }
    pub fn record_failure(&mut self, origin: Option<url::Origin>) {
        // The origin circuit absorbs an isolated CDN outage while its peer makes progress.
        if let Some(origin) = origin
            && self.asset_failure.get_or_insert_with(|| origin.clone()) == &origin
        {
            self.isolated_failures += 1;
            return;
        }
        self.failures += 1;
    }
    fn grow(&mut self) {
        let step = if self.slow_start {
            self.size
        } else {
            GROWTH_MIN_STEP.max(self.size / GROWTH_DIVISOR)
        };
        self.size = (self.size + step).min(self.cap);
    }
    fn interval(&self) -> Duration {
        if self.assets && self.slow_start && self.tiny >= TINY_COMPLETION_THRESHOLD {
            ASSET_TINY_INTERVAL
        } else {
            EVALUATION_INTERVAL
        }
    }
    pub fn evaluate(&mut self, active: usize, queued: bool) {
        let now = Instant::now();
        let elapsed = now - self.start;
        if elapsed < self.interval() {
            return;
        }
        let tiny = self.tiny > 0 && self.tiny * TINY_SHARE_FACTOR >= self.completed;
        let work = if tiny {
            self.tiny as f64
        } else {
            self.bytes as f64
        };
        let rate = work / elapsed.as_secs_f64();
        let mut failures = std::mem::take(&mut self.failures);
        let isolated = self.asset_failure.take().is_some();
        let local = std::mem::take(&mut self.isolated_failures);
        if work == 0. || failures > 0 {
            failures += local;
        }
        let saturated = std::mem::take(&mut self.saturated);
        let completed = std::mem::take(&mut self.completed);
        self.tiny = 0;
        self.batch_successes = 0;
        self.bytes = 0;
        self.start = now;
        if !(queued || saturated) || self.frozen.is_some() {
            self.previous = None;
            self.increased_from = None;
            return;
        }
        let previous = self.previous.replace((tiny, rate));
        if now < self.hold {
            return;
        }
        if failures >= FAILURE_MIN.max(completed.div_ceil(FAILURE_DIVISOR)) {
            self.size = (self.size * SHRINK_NUMERATOR / SHRINK_DENOMINATOR)
                .max(SHRINK_FLOOR)
                .min(self.cap);
            self.increased_from = None;
            self.slow_start = false;
            self.hold = now + SHRINK_HOLD;
            return;
        }
        let Some((_, prior)) = previous.filter(|(unit, prior)| *unit == tiny && *prior > 0.) else {
            return;
        };
        let growth = rate / prior;
        let busy = saturated || active * BUSY_DENOMINATOR >= self.size * BUSY_NUMERATOR;
        self.slow_start &=
            failures == 0 && (growth >= GROWTH_THRESHOLD || self.increased_from.is_none() && busy);
        if let Some(old) = self.increased_from.take()
            && growth < REVERT_THRESHOLD
        {
            self.slow_start = false;
            self.size = old.min(self.cap);
            self.hold = now + REVERT_HOLD;
        } else if self.size < self.cap && failures == 0 && !isolated && (self.slow_start || busy) {
            self.increased_from = Some(self.size);
            self.grow();
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/connections/window.rs"]
mod tests;
