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
        let count = count as u64;
        let point = |index: u64| total / count * index + (total % count).min(index);
        let pending = (0..count)
            .map(|i| Pending {
                work: Work::fresh(ByteRange {
                    start: point(i),
                    end: point(i + 1),
                }),
                delay: Delay::new(Duration::ZERO),
            })
            .collect();
        Self { pending }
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
        *self = Self::stripes(end - start, count);
        for pending in &mut self.pending {
            pending.work.interval.start += start;
            pending.work.interval.end += start;
        }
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
    }

    // Split fresh gaps before reopening connections after a throttle. Cutting
    // an active range can leave it sending bytes while the next request opens.
    pub(super) fn balance_gaps(&mut self, slots: usize, width: usize, minimum: u64) {
        let lanes = width.min(slots).max(1);
        let target = self.unwritten().div_ceil(lanes as u64).max(minimum);
        while self.pending.len() < slots
            && let Some(suffix) = self.split_gap(target, minimum)
        {
            self.pending.push(suffix);
        }
        // Start the longest gaps first. With swap_remove(0) the next
        // available item comes from the end of the vector.
        self.pending.sort_unstable_by_key(|p| {
            let range = p.work.interval();
            range.end - range.start
        });
        if !self.pending.is_empty() {
            self.pending.rotate_right(1);
        }
    }

    fn split_gap(&mut self, target: u64, minimum: u64) -> Option<Pending> {
        let gap = self
            .pending
            .iter_mut()
            .filter(|p| !p.work.is_recovery() && p.delay.remaining().is_zero())
            .map(|p| &mut p.work.interval)
            .max_by_key(|r| r.end - r.start)?;
        let length = gap.end - gap.start;
        if length.saturating_sub(target) < minimum {
            return None;
        }
        let end = gap.end;
        gap.end = gap.start + target;
        let interval = ByteRange {
            start: gap.end,
            end,
        };
        Some(Pending {
            work: Work::fresh(interval),
            delay: Delay::new(Duration::ZERO),
        })
    }

    pub(super) fn missing(total: u64, done: &[[u64; 2]]) -> Self {
        let mut cursor = 0;
        let pending = done
            .iter()
            .copied()
            .chain([[total, total]])
            .filter_map(|[end, next]| {
                let start = std::mem::replace(&mut cursor, next);
                (start < end).then(|| Pending {
                    work: Work::fresh(ByteRange { start, end }),
                    delay: Delay::new(Duration::ZERO),
                })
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
        self.pending
            .iter()
            .map(|pending| {
                let interval = pending.work.interval;
                interval.end - interval.start
            })
            .sum()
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
    fn suspended(&self) -> bool {
        matches!(self.work.failure, Some(TransferError::CoolingDown(_)))
    }

    fn merge(&mut self, other: &Self) -> bool {
        let left = self.work.interval;
        let right = other.work.interval;
        if !self.work.is_recovery()
            || !other.work.is_recovery()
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
