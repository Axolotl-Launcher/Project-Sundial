// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Start with a small set of disjoint ranges, then spend more slots when they can help.

use super::{
    Profile,
    schedule::Schedule,
    segments::{Pace, Segments},
    startup::{Decision, Opening, medium},
};
use crate::transfer::Transfer;
use axlauncher_network_spi::{ByteRange, Network};
use std::time::Duration;
use tokio::time::Instant;

/// Quiet time before the range ramp settles.
const SETTLE_TIME: std::time::Duration = Duration::from_secs(3);
/// Minimum delay before the next ramp probe.
const PROBE_MIN_DELAY: std::time::Duration = Duration::from_secs(1);

pub(crate) const INITIAL: usize = 8;
pub(crate) const TRIAL: usize = 16;
pub(crate) const SAMPLE: Duration = Duration::from_millis(300);
const MIB: f64 = 1024. * 1024.;

pub(super) struct Ramp {
    pub(super) max: usize,
    pub(super) staged: bool,
    width: usize,
    start: Instant,
    pub(super) next: Option<Instant>,
    left: u64,
    measured: Instant,
    startup: Option<(Duration, u64)>,
    baseline: Option<f64>,
    opening: Option<Opening>,
}

impl Ramp {
    pub(super) fn new(
        transfer: &Transfer<'_, impl Network>,
        policy: &Profile,
        work: &mut Schedule,
        total: u64,
        initial: Option<ByteRange>,
    ) -> Self {
        let budget = transfer.plan.budget;
        let max = budget.recoverable_width(transfer.source, policy.parallelism);
        let fresh = initial.map_or_else(
            || work.untouched(total),
            |first| first.start == 0 && first.end < total,
        );
        let staged = fresh
            && transfer.plan.trusted
            && budget.unsplit()
            && transfer.resources.capped_window(transfer.origin).is_none()
            && max > INITIAL
            && (total / max as u64 >= policy.min_split
                || initial.is_some() && medium(policy, total))
            && transfer.share.is_none_or(|share| share.target() >= INITIAL);
        let opening = (staged && initial.is_some())
            .then(|| Opening::new(policy, total))
            .flatten();
        let opening = opening.map(|plan| {
            let quick = transfer
                .signal
                .header_time()
                .is_some_and(|time| time < crate::profile::QUICK_OPEN);
            plan.confirm(work, quick)
        });
        let slots = budget.resumed_slots(transfer.source);
        work.resume_siblings(slots);
        let resumed = slots > 0 && initial.is_none();
        let start = Instant::now();
        if staged && initial.is_none() {
            *work = Schedule::stripes(total, max);
        } else if resumed {
            let ceiling = transfer
                .resources
                .capped_window(transfer.origin)
                .unwrap_or(max);
            let floor =
                super::segments::opening_minimum(policy.min_split, transfer.range_endgame());
            work.balance_gaps(slots, max.min(ceiling), floor);
        }
        Self {
            max,
            staged: staged || resumed,
            width: if let Some(plan) = opening {
                plan.size()
            } else if staged {
                INITIAL
            } else {
                max
            },
            opening,
            start,
            next: staged.then_some(start + SAMPLE),
            left: total,
            measured: start,
            startup: None,
            baseline: None,
        }
    }

    pub(super) fn width(
        &mut self,
        work: &mut Schedule,
        segments: &Segments,
        now: Instant,
        capped: Option<usize>,
    ) -> usize {
        // Do not mistake an explicit bandwidth limit for per-connection shaping.
        if capped.is_some() && self.next.is_some() {
            self.reset_sample(work.unwritten() + segments.unwritten(), now);
        }
        if self.next.is_none_or(|t| now < t) {
            return capped.map_or(self.width, |limit| self.width.min(limit));
        }
        if let Some(opening) = &mut self.opening {
            let decision = opening.assess(work, segments, now - self.start);
            self.apply(decision, now);
            return self.width;
        }
        let left = work.unwritten() + segments.unwritten();
        let rate = self.left.saturating_sub(left) as f64 / (now - self.measured).as_secs_f64();
        self.left = left;
        self.measured = now;
        self.next = None;
        let elapsed = now - self.start;
        if self.startup.is_none() && segments.waiting_for_peers() && elapsed < SETTLE_TIME {
            self.next = Some(now + SAMPLE);
            return self.width;
        }
        if rate > 0. {
            self.startup.get_or_insert((elapsed, left));
        }
        if let Some(prior) = self.baseline.take() {
            return self.finish_probe(work, now, rate, prior);
        }
        let sustained = self.sustained_rate(elapsed).filter(|_| rate > 0.);
        let rate = sustained.unwrap_or(rate);
        let slow = sustained.is_some() && rate < 2. * MIB;
        let pace = segments.pace(slow);
        let steady = rate > 0. && pace == Pace::Uniform;
        if slow && pace == Pace::Uneven && elapsed >= SETTLE_TIME {
            work.combine_fresh(INITIAL);
            return self.width;
        }
        // Probe before expanding when the signal is late and ambiguous.
        let uncertain = elapsed >= SAMPLE * 6 && steady && (MIB..2. * MIB).contains(&rate);
        if uncertain || elapsed >= SETTLE_TIME && !(steady && rate < MIB) {
            return self.probe_slow_path(now, rate, steady);
        }
        if rate >= 2. * MIB || steady {
            self.expand(work, rate, steady, now);
            return self.width;
        }
        let delay = if elapsed < SAMPLE * 9 {
            SAMPLE
        } else {
            SAMPLE * 5
        };
        self.next = Some(now + delay);
        self.width
    }

    pub(super) fn completed(&mut self) {
        // The sample is meaningful only while the original group is intact.
        if self.opening.take().is_some() {
            self.next = None;
        }
    }

    fn apply(&mut self, decision: Decision, now: Instant) {
        self.next = None;
        match decision {
            Decision::Sample => self.next = Some(now + SAMPLE),
            Decision::Keep => {}
            Decision::Reuse => self.staged = false,
            Decision::Expand(width) => self.width = width,
        }
    }

    fn reset_sample(&mut self, left: u64, now: Instant) {
        self.left = left;
        self.start = now;
        self.measured = now;
        self.startup = None;
        self.baseline = None;
        if let Some(opening) = &mut self.opening {
            opening.reset_sample();
        }
        self.next = Some(now + SAMPLE);
    }

    // Start after the first body sample so handshakes and a burst following
    // a quiet period do not distort the rate used to judge the next step.
    fn sustained_rate(&self, elapsed: Duration) -> Option<f64> {
        let (startup, left) = self.startup?;
        let interval = elapsed - startup;
        (interval >= SAMPLE * 3)
            .then(|| left.saturating_sub(self.left) as f64 / interval.as_secs_f64())
    }

    fn probe_slow_path(&mut self, now: Instant, rate: f64, steady: bool) -> usize {
        if rate > 0. && (rate < MIB || steady) {
            self.probe(now, rate, SETTLE_TIME, TRIAL);
        }
        self.width
    }

    fn expand(&mut self, work: &mut Schedule, rate: f64, steady: bool, now: Instant) {
        // With little work left, reusing warm connections can save a whole
        // round of handshakes. Slow starts make that especially important.
        let (startup, _) = self.startup.unwrap_or_default();
        // Similar progress across slow connections indicates a per-stream cap.
        // In that case a new stream can pay for itself even on a shorter file.
        let capped = steady && rate <= 4. * MIB;
        let (rounds, trial) = if capped { (5., 32) } else { (8., TRIAL) };
        let reuse = if startup >= SAMPLE * 3 { INITIAL } else { 12 };
        if self.max > TRIAL && self.left as f64 <= rate * startup.as_secs_f64() * rounds {
            work.combine_fresh(INITIAL);
            self.width = reuse;
        } else if self.max > 32 {
            self.probe(now, rate, self.probe_delay(), trial);
        } else {
            self.width = self.max;
        }
    }

    fn probe_delay(&self) -> Duration {
        let (startup, _) = self.startup.unwrap_or_default();
        (startup * 2).max(PROBE_MIN_DELAY)
    }

    // Compare committed bytes over the probe interval, including setup cost.
    fn probe(&mut self, now: Instant, rate: f64, delay: Duration, trial: usize) {
        self.width = self.max.min(trial);
        self.baseline = Some(rate);
        self.next = Some(now + delay);
    }

    fn finish_probe(&mut self, work: &mut Schedule, now: Instant, rate: f64, prior: f64) -> usize {
        // A successful 16-stream probe can still sit just below the server's
        // throttle threshold. Give a rejection at 32 time to reach us.
        if rate > prior * 1.25 && self.width * 2 < self.max {
            self.probe(now, rate, self.probe_delay(), self.width * 2);
        } else if rate > prior * 1.25 {
            self.width = self.max;
        } else if rate < prior * 1.05 {
            self.width = INITIAL;
            work.combine_fresh(INITIAL);
        }
        self.width
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/ranges/ramp.rs"]
mod tests;
