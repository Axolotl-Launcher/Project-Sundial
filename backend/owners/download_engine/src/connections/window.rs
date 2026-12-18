// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::NonZeroU64;
use tokio::time::{Duration, Instant};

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
    tiny: usize,
    failures: usize,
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
            tiny: 0,
            failures: 0,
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
    }
    pub fn record_failure(&mut self) {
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
    pub fn evaluate(&mut self, active: usize, queued: bool) {
        let now = Instant::now();
        let elapsed = now - self.start;
        if elapsed < Duration::from_secs(1) {
            return;
        }
        let tiny = self.tiny > 0 && self.tiny * 2 >= self.completed;
        let work = if tiny {
            self.tiny as f64
        } else {
            self.bytes as f64
        };
        let rate = work / elapsed.as_secs_f64();
        let failures = std::mem::take(&mut self.failures);
        let completed = std::mem::take(&mut self.completed);
        self.tiny = 0;
        self.bytes = 0;
        self.start = now;
        if !queued || self.frozen.is_some() {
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
            self.hold = now + Duration::from_secs(3);
            return;
        }
        let Some((_, prior)) = previous.filter(|(unit, prior)| *unit == tiny && *prior > 0.) else {
            return;
        };
        let growth = rate / prior;
        self.slow_start &= failures == 0 && growth >= 1.20;
        if let Some(old) = self.increased_from.take()
            && growth < 1.05
        {
            self.size = old.min(self.cap);
            self.hold = now + Duration::from_secs(5);
        } else if self.size < self.cap
            && failures == 0
            && (self.slow_start || active * 10 >= self.size * 9 && growth >= 1.05)
        {
            self.increased_from = Some(self.size);
            self.grow();
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/connections/window.rs"]
mod tests;
