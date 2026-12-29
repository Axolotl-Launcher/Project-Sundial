// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::NonZeroU64;
use tokio::time::{Duration, Instant};

/// Connection window interval for tiny assets.
const TINY_ASSET_INTERVAL: std::time::Duration = Duration::from_millis(250);
/// Default connection window interval.
const STANDARD_INTERVAL: std::time::Duration = Duration::from_secs(1);
/// How long a failed connection stays out of rotation.
const FAILURE_HOLD: std::time::Duration = Duration::from_secs(3);
/// How long a slow connection is held back.
const SLOW_HOLD: std::time::Duration = Duration::from_secs(5);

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
            size: cap.min(32),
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
            cap.min(32).max(self.size)
        } else {
            self.size
        };
        self.size = self.frozen.unwrap_or(desired).min(cap);
        self.cap = cap;
    }
    pub fn set_rate(&mut self, rate: Option<NonZeroU64>) {
        let freeze = rate.map(|r| (r.get() / (256 * 1024)).clamp(4, 64) as usize);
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
        if self.batch_successes >= self.size.div_ceil(2) {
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
        self.size = self.size.max(64).min(self.cap);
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
            4.max(self.size / 8)
        };
        self.size = (self.size + step).min(self.cap);
    }
    fn interval(&self) -> Duration {
        if self.assets && self.slow_start && self.tiny >= 32 {
            TINY_ASSET_INTERVAL
        } else {
            STANDARD_INTERVAL
        }
    }
    pub fn evaluate(&mut self, active: usize, queued: bool) {
        let now = Instant::now();
        let elapsed = now - self.start;
        if elapsed < self.interval() {
            return;
        }
        let tiny = self.tiny > 0 && self.tiny * 2 >= self.completed;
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
        if failures >= 3.max(completed.div_ceil(20)) {
            self.size = (self.size * 7 / 10).max(8).min(self.cap);
            self.increased_from = None;
            self.slow_start = false;
            self.hold = now + FAILURE_HOLD;
            return;
        }
        let Some((_, prior)) = previous.filter(|(unit, prior)| *unit == tiny && *prior > 0.) else {
            return;
        };
        let growth = rate / prior;
        let busy = saturated || active * 10 >= self.size * 9;
        self.slow_start &=
            failures == 0 && (growth >= 1.20 || self.increased_from.is_none() && busy);
        if let Some(old) = self.increased_from.take()
            && growth < 1.05
        {
            self.slow_start = false;
            self.size = old.min(self.cap);
            self.hold = now + SLOW_HOLD;
        } else if self.size < self.cap && failures == 0 && !isolated && (self.slow_start || busy) {
            self.increased_from = Some(self.size);
            self.grow();
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/connections/window.rs"]
mod tests;
