// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use axlauncher_network_spi::ByteRange;

use crate::retry::{Attempts, Delay, WaitBudget};
use crate::transfer::{CopyResult, TransferError};

pub(super) struct Work {
    interval: ByteRange,
    failure: Option<TransferError>,
}

impl Work {
    pub(super) fn fresh(interval: ByteRange) -> Self {
        Self {
            interval,
            failure: None,
        }
    }

    pub(super) fn interval(&self) -> ByteRange {
        self.interval
    }

    pub(super) fn is_recovery(&self) -> bool {
        self.failure.is_some()
    }

    fn wait_exceeded(self) -> TransferError {
        match self.failure {
            Some(error) => TransferError::RangeWaitExceeded(Box::new(error)),
            None => TransferError::RetryWaitExceeded,
        }
    }

    fn attempts_exceeded(self) -> TransferError {
        match self.failure {
            Some(error) => TransferError::RangeRecoveryExhausted(Box::new(error)),
            None => TransferError::RecoveryExhausted,
        }
    }
}

struct Pending {
    work: Work,
    delay: Delay,
}

#[derive(Default)]
pub(super) struct Schedule {
    pending: Vec<Pending>,
}

impl Schedule {
    pub(super) fn untouched(&self, total: u64) -> bool {
        let [pending] = self.pending.as_slice() else {
            return false;
        };
        !pending.work.is_recovery()
            && pending.delay.remaining().is_zero()
            && pending.work.interval
                == ByteRange {
                    start: 0,
                    end: total,
                }
    }

    pub(super) fn stripes(total: u64, count: usize) -> Self {
        Self::partition(total, count, 1..=count)
    }

    pub(super) fn partition(
        total: u64,
        count: usize,
        cuts: impl IntoIterator<Item = usize>,
    ) -> Self {
        let count = count as u64;
        let mut start = 0;
        let pending = cuts
            .into_iter()
            .map(|i| {
                let i = i as u64;
                let end = total / count * i + (total % count).min(i);
                let interval = ByteRange { start, end };
                start = end;
                Pending::fresh(interval)
            })
            .collect();
        Self { pending }
    }

    pub(super) fn push_range(&mut self, interval: ByteRange) {
        self.pending.push(Pending::fresh(interval));
    }

    pub(super) fn add_stripes(&mut self, range: ByteRange, count: usize) {
        let mut stripes = Self::stripes(range.end - range.start, count);
        for stripe in &mut stripes.pending {
            stripe.work.interval.start += range.start;
            stripe.work.interval.end += range.start;
        }
        self.pending.extend(stripes.pending);
    }

    // Only redivide a single continuous run of untouched work. In-flight
    // ranges, resume gaps, backoff and failed intervals retain their bounds.
    pub(super) fn combine_fresh(&mut self, count: usize) {
        if count == 0
            || self.pending.len() <= count
            || self
                .pending
                .iter()
                .any(|p| p.work.is_recovery() || !p.delay.remaining().is_zero())
        {
            return;
        }
        let mut intervals: Vec<_> = self.pending.iter().map(|p| p.work.interval()).collect();
        intervals.sort_unstable_by_key(|r| r.start);
        if intervals
            .windows(2)
            .any(|pair| pair[0].end != pair[1].start)
        {
            return;
        }
        let start = intervals[0].start;
        let end = intervals[intervals.len() - 1].end;
        self.pending.clear();
        self.add_stripes(ByteRange { start, end }, count);
    }

    // Charge one recovery for a wave. Cancelled siblings can spend the
    // interrupted range allowance, just like gaps in a persistent stage.
    pub(super) fn resume_siblings(&mut self, slots: usize) {
        // A request at offset zero always spends a recovery. Otherwise
        // keep the smallest gap intact so we can redistribute longer gaps.
        let Some(charged) = self
            .pending
            .iter()
            .filter(|p| p.suspended())
            .map(|p| p.work.interval())
            .min_by_key(|r| (r.start != 0, r.end - r.start))
        else {
            return;
        };
        for sibling in self
            .pending
            .iter_mut()
            .filter(|p| p.suspended() && p.work.interval() != charged)
            .take(slots)
        {
            sibling.work.failure = None;
        }
        // A small origin window can leave many adjacent requests waiting
        // for admission. Join them to restored siblings before distributing
        // the work. Keep charged recoveries and delayed requests separate.
        self.pending.sort_unstable_by_key(|p| p.work.interval.start);
        self.pending
            .dedup_by(|next, previous| previous.join_ready(next));
    }

    // Split fresh gaps before reopening connections after a throttle. Cutting
    // an active range can leave it sending bytes while the next request opens.
    pub(super) fn balance_gaps(&mut self, slots: usize, width: usize, minimum: u64) {
        let lanes = width.min(slots).max(1);
        let target = self.unwritten().div_ceil(lanes as u64).max(minimum);
        let mut loads = vec![0; lanes];
        let sole = self.pending.len() == 1;
        let mut gaps = std::mem::take(&mut self.pending);
        gaps.sort_unstable_by_key(Pending::length);
        // With one gap per lane, let the largest fill the exact deficits
        // left by the others. Each top-up must fit the split floor.
        if gaps.len() == lanes
            && slots >= lanes * 2 - 1
            && !gaps[lanes - 1].work.is_recovery()
            && gaps[..lanes - 1]
                .iter()
                .all(|gap| gap.length() <= target.saturating_sub(minimum))
        {
            gaps.rotate_right(1);
        }
        while let Some(load) = loads.iter_mut().min()
            && let Some(mut gap) = gaps.pop()
        {
            // The least loaded connection is expected to become free first.
            // Fill its remaining share even when the next gap is smaller
            // than a full share. Each cut consumes one more request.
            let room = target.saturating_sub(*load);
            let spare = self.pending.len() + gaps.len() + 1 < slots;
            // A throttle can merge all the work into one recovery. Charge
            // its prefix once and spend restored credits on the suffix.
            let ready = !gap.work.is_recovery() || sole && gap.suspended();
            gap.fill(room, minimum, spare && ready, &mut gaps);
            *load += gap.length();
            self.pending.push(gap);
        }
        // next() swaps the last item into position zero after each dispatch.
        if let Some((_, rest)) = self.pending.split_first_mut() {
            rest.reverse();
        }
    }

    pub(super) fn longest_first(&mut self) {
        self.pending
            .sort_unstable_by_key(|p| (p.length(), std::cmp::Reverse(p.work.interval.start)));
        if !self.pending.is_empty() {
            self.pending.rotate_right(1);
        }
    }

    pub(super) fn missing(total: u64, done: &[[u64; 2]]) -> Self {
        let mut cursor = 0;
        let pending = done
            .iter()
            .copied()
            .chain([[total, total]])
            .filter_map(|[end, next]| {
                let start = std::mem::replace(&mut cursor, next);
                (start < end).then(|| Pending::fresh(ByteRange { start, end }))
            })
            .collect();
        Self { pending }
    }
    pub(super) fn next(&mut self) -> Option<Work> {
        let index = self
            .pending
            .iter()
            .position(|pending| pending.delay.remaining().is_zero())?;
        Some(self.pending.swap_remove(index).work)
    }

    fn earliest(&self) -> Option<usize> {
        self.pending
            .iter()
            .enumerate()
            .min_by_key(|(_, pending)| pending.delay.remaining())
            .map(|(index, _)| index)
    }

    pub(super) fn exhausted(&mut self) -> Option<TransferError> {
        let index = self.earliest()?;
        Some(self.pending.swap_remove(index).work.attempts_exceeded())
    }

    pub(super) fn next_delay(&self) -> Option<Duration> {
        self.earliest()
            .map(|index| self.pending[index].delay.remaining())
    }

    pub(super) async fn wait_next(&mut self, wait: &mut WaitBudget) -> Result<bool, TransferError> {
        let Some(index) = self.earliest() else {
            return Ok(false);
        };
        let delay = self.pending[index].delay.remaining();
        if !wait.allows(delay) {
            let failed = self.pending.swap_remove(index);
            return Err(failed.work.wait_exceeded());
        }
        wait.wait(delay).await;
        Ok(true)
    }

    pub(super) fn unwritten(&self) -> u64 {
        self.pending.iter().map(Pending::length).sum()
    }

    pub(super) fn completed(
        &mut self,
        attempts: &Attempts,
        mut work: Work,
        result: CopyResult,
        cooldown: &mut Option<TransferError>,
    ) -> Result<(), TransferError> {
        let Err(error) = result.result else {
            return Ok(());
        };
        if matches!(error, TransferError::RecoveryExhausted) {
            return Err(work.attempts_exceeded());
        }
        work.interval = ByteRange {
            start: result.end,
            end: result.limit,
        };
        if error.origin_throttle() {
            self.pause(work, error, result.dispatched, cooldown);
            return Ok(());
        }
        if !error.retryable() {
            return Err(error);
        }
        if result.end < result.limit {
            let delay = attempts.backoff(error.retry_hint());
            work.failure = Some(error);
            self.requeue(Pending { work, delay });
        }
        Ok(())
    }

    fn pause(
        &mut self,
        mut work: Work,
        error: TransferError,
        dispatched: bool,
        cooldown: &mut Option<TransferError>,
    ) {
        if dispatched {
            work.failure = error.throttle_status().map(TransferError::CoolingDown);
        }
        cooldown.get_or_insert(error);
        if work.interval.start < work.interval.end {
            self.requeue(Pending {
                work,
                delay: Delay::new(Duration::ZERO),
            });
        }
    }

    fn requeue(&mut self, mut pending: Pending) {
        while let Some(index) = self.pending.iter().position(|other| pending.merge(other)) {
            self.pending.swap_remove(index);
        }
        self.pending.push(pending);
    }
}

impl Pending {
    fn fresh(interval: ByteRange) -> Self {
        Self {
            work: Work::fresh(interval),
            delay: Delay::new(Duration::ZERO),
        }
    }

    fn length(&self) -> u64 {
        self.work.interval.end - self.work.interval.start
    }

    fn join_ready(&mut self, next: &Self) -> bool {
        if self.work.interval.end != next.work.interval.start
            || self.work.is_recovery()
            || next.work.is_recovery()
            || !self.delay.remaining().is_zero()
            || !next.delay.remaining().is_zero()
        {
            return false;
        }
        self.work.interval.end = next.work.interval.end;
        true
    }

    fn fill(&mut self, bytes: u64, minimum: u64, spare: bool, gaps: &mut Vec<Self>) {
        if !spare
            || !self.delay.remaining().is_zero()
            || bytes < minimum
            || self.length().saturating_sub(bytes) < minimum
        {
            return;
        }
        let gap = &mut self.work.interval;
        let end = gap.end;
        gap.end = gap.start + bytes;
        let rest = Self::fresh(ByteRange {
            start: gap.end,
            end,
        });
        let index = gaps.partition_point(|p| p.length() < rest.length());
        gaps.insert(index, rest);
    }

    fn suspended(&self) -> bool {
        matches!(self.work.failure, Some(TransferError::CoolingDown(_)))
    }

    fn merge(&mut self, other: &Self) -> bool {
        let left = self.work.interval;
        let right = other.work.interval;
        if !self.work.is_recovery()
            || !other.work.is_recovery()
            || self.suspended() != other.suspended()
            || (left.end != right.start && right.end != left.start)
        {
            return false;
        }
        self.work.interval = ByteRange {
            start: left.start.min(right.start),
            end: left.end.max(right.end),
        };
        if self.delay.remaining() < other.delay.remaining() {
            self.delay = other.delay;
        }
        true
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/ranges/schedule.rs"]
mod tests;
