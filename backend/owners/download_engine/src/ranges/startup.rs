// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep useful work on the first connections while measuring the path.

use std::time::Duration;

use super::{Profile, schedule::Schedule, segments::Segments};
use crate::transfer::SegmentActivity;
use axlauncher_network_spi::ByteRange;

const GROUP: usize = 5;
const QUICK: usize = 8;
const KIB: u64 = 1024;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Sample,
    Keep,
    Reuse,
    Expand(usize),
}

#[derive(Clone, Copy)]
pub(super) struct Opening {
    width: usize,
    total: u64,
    size: usize,
}

pub(super) fn opening(profile: &Profile, total: u64, count: usize) -> Schedule {
    let Some(opening) = Opening::new(profile, total) else {
        return Schedule::stripes(total, count);
    };
    opening.layout()
}

impl Opening {
    pub(super) fn new(profile: &Profile, total: u64) -> Option<Self> {
        let width = profile.parallelism;
        (width >= 32 && total / width as u64 >= profile.min_split).then_some(Self {
            width,
            total,
            size: GROUP,
        })
    }

    pub(super) fn size(self) -> usize {
        self.size
    }

    pub(super) fn confirm(mut self, work: &mut Schedule, quick: bool) -> Self {
        if quick {
            // The connection was ready before the second sample. Spread
            // work more widely without changing the validated first range.
            self.size = QUICK;
            let mut plan = self.layout();
            plan.next();
            *work = plan;
        }
        self
    }

    fn layout(self) -> Schedule {
        // The first response and preconnected peer get a head start.
        // next() takes the first interval, then proceeds from the back.
        let shares = self.shares(self.width);
        let order = std::iter::once(&shares[0]).chain(shares[1..self.size].iter().rev());
        let mut end = 0;
        Schedule::partition(
            self.total,
            self.width,
            order.map(|&n| {
                end += n;
                end
            }),
        )
    }

    fn shares(self, width: usize) -> [usize; QUICK] {
        let mut parts = [0; QUICK];
        let peers = self.size - 2;
        parts[0] = width * 9 / 16;
        let warm = if self.size == QUICK { 7 } else { 5 };
        parts[1] = (width * warm / 32).min(width - parts[0] - peers);
        let tail = width - parts[0] - parts[1];
        for (i, n) in parts[2..self.size].iter_mut().enumerate() {
            *n = tail / peers + usize::from(i < tail % peers);
        }
        parts
    }

    pub(super) fn assess(
        self,
        work: &mut Schedule,
        segments: &Segments,
        elapsed: Duration,
    ) -> Decision {
        let Some(group) = segments.opening(self.size) else {
            return Decision::Keep;
        };
        if work.next_delay().is_some() {
            return Decision::Keep;
        }
        let moved = std::array::from_fn(|i| group[i].copied());
        let decision = self.classify(moved, elapsed);
        let Decision::Expand(width) = decision else {
            return decision;
        };
        // Allow for the slow start of a cold connection as well as the
        // wait for the preceding group. Bound the lead on very fast paths.
        let step = (moved[0] as f64 * 1.25 / elapsed.as_secs_f64()) as u64;
        let step = step.clamp(96 * KIB, 216 * KIB);
        for (i, (stream, count)) in group.iter().zip(self.shares(width)).enumerate() {
            release(work, stream, count, segments.opening_floor(), step, i);
        }
        work.longest_first();
        decision
    }

    // Two slow connections with comparable progress can justify
    // the next group. New requests still wait for positive response headers.
    fn early(self, elapsed: Duration, fastest: u64, other: u64) -> Decision {
        if elapsed >= Duration::from_millis(600)
            && (48 * KIB..=128 * KIB).contains(&fastest)
            && other >= 48 * KIB
        {
            Decision::Expand(self.width)
        } else {
            Decision::Sample
        }
    }

    fn classify(self, [head, warm, a, b, c]: [u64; GROUP], elapsed: Duration) -> Decision {
        let fastest = head.max(warm);
        if elapsed < Duration::from_millis(900) {
            return self.early(elapsed, fastest, head.min(warm));
        }
        let low = a.min(b).min(c);
        let high = a.max(b).max(c);
        // Compare peers launched together. On a fast shared path they may
        // all be slow while the first connection is still accelerating.
        let uniform = low > 0 && high - low <= (low / 2).max(24 * KIB);
        let close = head.min(warm) >= fastest / 2 && (fastest < 384 * KIB || low >= fastest / 3);
        let late = elapsed >= Duration::from_secs(2);
        let caught_up = fastest < 128 * KIB && low >= fastest / 4;
        if uniform && fastest >= 64 * KIB && (close || caught_up || late && low >= fastest / 3) {
            // Leave at least two samples' worth of work for a new connection.
            let slots = self.total / fastest / 2;
            return Decision::Expand(
                slots.clamp((self.size * 2) as u64, self.width as u64) as usize
            );
        }
        // A slow return path delays ACKs on every stream. Repeatedly
        // splitting the tail then crowds out the ACKs of the first group.
        let progressing = head + warm + a + b + c >= self.total / 16;
        if fastest >= 1536 * KIB || late && progressing {
            return Decision::Keep;
        }
        if late {
            return Decision::Reuse;
        }
        Decision::Sample
    }
}

// Leave the head start on the active connection. Only publish the suffix
// after split() has checked outstanding writes and shortened the live range.
fn release(
    work: &mut Schedule,
    stream: &SegmentActivity,
    count: usize,
    minimum: u64,
    step: u64,
    index: usize,
) {
    if count < 2 {
        return;
    }
    let range = stream.request();
    let length = range.end - range.start;
    let lead = match index {
        0 => 3 * step,
        1 => 5 * step / 2,
        _ => 2 * step,
    };
    let retained =
        (length / count as u64 + lead).min(length.saturating_sub((count - 1) as u64 * minimum));
    let Some(tail) = stream.split(range.start + retained) else {
        return;
    };
    stagger(work, tail, count - 1, minimum, step * 7 / 8);
}

// Each successive group waits for the preceding responses. Shift some
// bytes from late starters to the earlier groups without shrinking any
// stripe below the active split floor.
fn stagger(work: &mut Schedule, tail: ByteRange, count: usize, minimum: u64, step: u64) {
    let length = tail.end - tail.start;
    let n = count as u64;
    // The first eighth, third and two thirds start roughly three,
    // two and one admission rounds ahead of the final group.
    let weight = |i: u64| match (2 * i + 1) * 12 / n {
        0..3 => 3,
        3..8 => 2,
        8..16 => 1,
        _ => 0,
    };
    let total = (0..n).map(weight).sum::<u64>();
    let step = step.min((length - minimum * n) / total.max(1));
    let base = (length - step * total) / n;
    let mut start = tail.start;
    for i in 0..n {
        let end = if i + 1 == n {
            tail.end
        } else {
            start + base + step * weight(i)
        };
        work.push_range(ByteRange { start, end });
        start = end;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/ranges/startup.rs"]
mod tests;
