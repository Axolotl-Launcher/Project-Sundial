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
const PAIR_MIN: u64 = 48 * KIB;
const BURST: u64 = 320 * KIB;
const FOURTH_SAMPLE: Duration = Duration::from_millis(1200);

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
    previous: [u64; 2],
    delayed: Option<(Duration, [u64; GROUP])>,
}

pub(super) fn opening(profile: &Profile, total: u64, count: usize) -> Schedule {
    let Some(opening) = Opening::new(profile, total) else {
        return Schedule::stripes(total, count);
    };
    opening.layout()
}

// With sixteen slots the smallest of the five initial ranges is
// one eighth of the file. Never undercut a custom split floor.
pub(super) fn medium(profile: &Profile, total: u64) -> bool {
    profile.parallelism == 16
        && profile.protocol == axlauncher_network_spi::DownloadProtocol::Http1
        && (crate::profile::MEDIUM..crate::profile::LARGE).contains(&total)
        && total / 8 >= profile.min_split
}

impl Opening {
    pub(super) fn new(profile: &Profile, total: u64) -> Option<Self> {
        let width = profile.parallelism;
        (medium(profile, total) || width >= 32 && total / width as u64 >= profile.min_split)
            .then_some(Self {
                width,
                total,
                size: GROUP,
                previous: [0; 2],
                delayed: None,
            })
    }

    pub(super) fn size(self) -> usize {
        self.size
    }

    pub(super) fn confirm(mut self, work: &mut Schedule, quick: bool) -> Self {
        if quick && self.width >= 32 {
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
        if self.width == 16 && width == 16 {
            // Two stripes per cold peer leave ten to share between
            // the first response and the preconnected peer.
            return [7, 3, 2, 2, 2, 0, 0, 0];
        }
        let mut parts = [0; QUICK];
        let peers = self.size - 2;
        // A fast shared path may keep this layout for the whole file.
        // Give the warm peer half the leader's share, leaving enough work
        // for the cold peers without concentrating the tail on one stream.
        parts[0] = width * 7 / 16;
        parts[1] = (width * 7 / 32).min(width - parts[0] - peers);
        let tail = width - parts[0] - parts[1];
        for (i, n) in parts[2..self.size].iter_mut().enumerate() {
            *n = tail / peers + usize::from(i < tail % peers);
        }
        parts
    }

    pub(super) fn reset_sample(&mut self) {
        self.previous = [0; 2];
        self.delayed = None;
    }

    pub(super) fn assess(
        &mut self,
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
        let decision = self.measure(moved, elapsed);
        let Decision::Expand(width) = decision else {
            self.previous = [moved[0], moved[1]];
            return decision;
        };
        // Allow for the slow start of a cold connection as well as the
        // wait for the preceding group. Bound the lead on very fast paths.
        let step = (moved[0] as f64 * 1.25 / elapsed.as_secs_f64()) as u64;
        let lead = if self.width == 16 {
            // The initial ranges already contain a large share of a
            // medium file. Leave the remaining connections useful work.
            96 * KIB
        } else if self.faster_group(elapsed, moved[0].max(moved[1])) {
            600 * KIB
        } else {
            216 * KIB
        };
        let step = step.clamp(96 * KIB, lead);
        // A wider plan must cross more groups of four admissions. Give
        // the earlier stripes extra work in proportion to the number
        // of slots selected for this transfer.
        let spread = step * 7 / 8 + step * width.saturating_sub(32) as u64 / 32;
        let minimum = segments.opening_floor();
        for (i, (stream, count)) in group.iter().zip(self.shares(width)).enumerate() {
            let head_start = match i {
                0 => 3 * step,
                1 => 5 * step / 2,
                _ => 2 * step,
            };
            release(work, stream, count, minimum, head_start, spread);
        }
        work.longest_first();
        decision
    }

    fn gains(self, head: u64, warm: u64) -> (u64, u64) {
        let x = head.saturating_sub(self.previous[0]);
        let y = warm.saturating_sub(self.previous[1]);
        (x.min(y), x.max(y))
    }

    fn early(self, elapsed: Duration, head: u64, warm: u64, cold: u64) -> Decision {
        // Once a cold peer delivers data, compare the peers launched together.
        if cold != 0 || elapsed < Duration::from_millis(600) {
            return Decision::Sample;
        }
        let fastest = head.max(warm);
        // When headers arrive separately, even a fast shared link can
        // still be below the byte threshold while leaving slow start.
        let previous = self.previous[0].max(self.previous[1]);
        if previous > 0 && fastest.saturating_sub(KIB) > previous.saturating_mul(3) {
            return Decision::Sample;
        }
        let paired = (PAIR_MIN..=128 * KIB).contains(&fastest) && head.min(warm) >= PAIR_MIN;
        // A late handshake skews total bytes. Look for two records of
        // progress on each stream since the previous sample, allowing
        // for headers and a record boundary.
        let (low, high) = self.gains(head, warm);
        let limited = self.width >= 32
            && (64 * KIB..=256 * KIB).contains(&fastest)
            && previous > 0
            && low + KIB >= 32 * KIB
            && high <= low * 2 + 16 * KIB;
        if paired || limited {
            Decision::Expand(self.width)
        } else {
            Decision::Sample
        }
    }

    // Similar totals alone can hide one accelerating stream. Compare the
    // last interval as well. A large burst is still consistent with a
    // shared path leaving slow start.
    fn steady_pair(self, head: u64, warm: u64) -> bool {
        let (low, high) = self.gains(head, warm);
        (1..=BURST).contains(&high) && low * 3 >= high * 2
    }

    // Only the third sample can rely on the leaders while the cold
    // connections are still behind. A late handshake or an earlier burst
    // makes similar byte counts on the new streams unreliable.
    fn leading_pair(self, elapsed: Duration, fastest: u64) -> bool {
        elapsed < FOURTH_SAMPLE
            && (fastest < 192 * KIB
                || self
                    .previous
                    .into_iter()
                    .all(|n| (PAIR_MIN..=BURST).contains(&n)))
    }

    fn faster_group(self, elapsed: Duration, fastest: u64) -> bool {
        (384 * KIB..640 * KIB).contains(&fastest) && self.leading_pair(elapsed, fastest)
    }

    fn expand(self, fastest: u64, fast: bool) -> Decision {
        // Earlier expansion gives cold connections more time to
        // catch up, so they can take smaller shares of the file.
        let slots = if fast {
            self.total / (fastest + fastest / 4)
        } else {
            self.total / fastest / 2
        };
        Decision::Expand(slots.clamp((self.size * 2) as u64, self.width as u64) as usize)
    }

    // Late handshakes can skew cumulative progress for the whole opening.
    // Take one more measurement from a common starting time before giving
    // up on a slow group. A shared path already making progress stays put.
    fn measure(&mut self, moved: [u64; GROUP], elapsed: Duration) -> Decision {
        let decision = self.classify(moved, elapsed);
        let fastest = moved[0].max(moved[1]);
        let slow = decision == Decision::Reuse && fastest < 1024 * KIB && self.width >= 32;
        if slow && self.delayed.is_none() {
            self.delayed = Some((elapsed, moved));
            return Decision::Sample;
        }
        let Some((at, baseline)) = self.delayed else {
            return decision;
        };
        if matches!(decision, Decision::Expand(_)) {
            // Extra sampling time must not count as extra throughput.
            let scale = (at.as_secs_f64() / elapsed.as_secs_f64()).max(0.5);
            return self.expand((fastest as f64 * scale) as u64, false);
        }
        let interval = elapsed - at;
        if interval < Duration::from_millis(900) {
            return Decision::Sample;
        }
        let gains = std::array::from_fn(|i| moved[i].saturating_sub(baseline[i]));
        if let expand @ Decision::Expand(_) = self.classify(gains, elapsed) {
            return expand;
        }
        if interval >= Duration::from_millis(1800) {
            Decision::Reuse
        } else {
            Decision::Sample
        }
    }

    fn classify(self, [head, warm, a, b, c]: [u64; GROUP], elapsed: Duration) -> Decision {
        let fastest = head.max(warm);
        let high = a.max(b).max(c);
        if elapsed < Duration::from_millis(900) {
            return self.early(elapsed, head, warm, high);
        }
        let low = a.min(b).min(c);
        // Compare peers launched together. On a fast shared path they may
        // all be slow while the first connection is still accelerating.
        let uniform = low > 0 && high - low <= (low / 2).max(24 * KIB);
        // At the third sample the cold peers may have received only a
        // few records. Let a steady leading pair unlock the next group.
        let fast = self.faster_group(elapsed, fastest)
            && low >= fastest / 16
            && self.steady_pair(head, warm);
        let slow = fastest < 384 * KIB && self.leading_pair(elapsed, fastest);
        let close = head.min(warm) >= (fastest / 2).saturating_sub(KIB)
            && (fast || slow || low >= fastest / 3);
        let late = elapsed >= Duration::from_secs(2);
        let caught_up = fastest < 128 * KIB && low >= fastest / 4;
        if uniform && fastest >= 64 * KIB && (close || caught_up || late && low >= fastest / 3) {
            return self.expand(fastest, fast);
        }
        // One late handshake can outlive the entire sampling window. Require
        // both leaders and two comparable cold streams before discounting it.
        // A moving outlier may already be racing a backup. Give that
        // request the full window before admitting the next group.
        let missing = low == 0 && elapsed >= Duration::from_millis(1500);
        let middle = a + b + c - high - low;
        if (late || missing) && late_peers([fastest, head.min(warm)], [low, middle, high], late) {
            return self.expand(fastest, false);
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

fn late_peers(
    [fastest, other]: [u64; 2],
    [low, middle, high]: [u64; 3],
    full_window: bool,
) -> bool {
    if !(64 * KIB..1024 * KIB).contains(&fastest) || high > fastest + 24 * KIB {
        return false;
    }
    let comparable = high - middle <= (middle / 2).max(24 * KIB) + KIB;
    if comparable && other.min(middle) + KIB >= fastest / 3 {
        return true;
    }
    // After two seconds, a single TLS record can still separate a delayed
    // peer from the threshold. Require both leaders and two advancing peers.
    if !full_window || fastest < 128 * KIB || other < fastest / 2 || middle < fastest / 4 {
        return false;
    }
    if comparable && middle + 16 * KIB >= fastest / 3 {
        return true;
    }
    // A wider spread is credible only if all three cold connections have
    // made progress and neither of the first two dominates the other.
    other * 3 >= fastest * 2 && low >= fastest / 8 && high <= middle * 2
}

// Leave the head start on the active connection. Only publish the suffix
// after split() has checked outstanding writes and shortened the live range.
fn release(
    work: &mut Schedule,
    stream: &SegmentActivity,
    count: usize,
    minimum: u64,
    head_start: u64,
    spread: u64,
) {
    if count < 2 {
        return;
    }
    let range = stream.request();
    let length = range.end - range.start;
    let retained = (length / count as u64 + head_start)
        .min(length.saturating_sub((count - 1) as u64 * minimum));
    let Some(tail) = stream.split(range.start + retained) else {
        return;
    };
    stagger(work, tail, count - 1, minimum, spread);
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
