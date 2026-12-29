// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;
use std::time::Duration;

use axlauncher_network_spi::ByteRange;
use tokio::time::Instant;

use crate::transfer::SegmentActivity;

pub(crate) const MIN_PEERS: usize = 6;
pub(crate) const SEGMENT_TIME: Duration = Duration::from_secs(2);

#[derive(PartialEq, Eq)]
pub(super) enum Pace {
    Unknown,
    Uniform,
    Uneven,
}

pub(super) struct Segments {
    base: u64,
    endgame: bool,
    running: Vec<Arc<SegmentActivity>>,
    first_open: bool,
}

impl Segments {
    pub(super) fn new(min_split: u64) -> Self {
        Self {
            base: min_split,
            endgame: false,
            running: Vec::new(),
            first_open: false,
        }
    }

    pub(super) fn set_endgame(&mut self, enabled: bool) -> bool {
        std::mem::replace(&mut self.endgame, enabled) != enabled
    }

    fn min_split(&self) -> u64 {
        minimum(self.base, self.endgame)
    }

    pub(super) fn start(&mut self, interval: ByteRange, opened: bool) -> Arc<SegmentActivity> {
        if self.running.is_empty() {
            self.first_open = opened;
        }
        let segment = Arc::new(SegmentActivity::new(interval, opened));
        self.running.push(segment.clone());
        segment
    }

    pub(super) fn finish(&mut self, segment: &Arc<SegmentActivity>) {
        if self
            .running
            .first()
            .is_some_and(|s| Arc::ptr_eq(s, segment))
        {
            self.first_open = false;
        }
        self.running.retain(|other| !Arc::ptr_eq(other, segment));
    }

    pub(super) fn opening_floor(&self) -> u64 {
        opening_minimum(self.base, self.endgame)
    }

    pub(super) fn opening(&self, size: usize) -> Option<&[Arc<SegmentActivity>]> {
        (self.first_open && self.running.len() == size).then_some(&self.running)
    }

    pub(super) fn unwritten(&self) -> u64 {
        self.running.iter().map(|segment| segment.unwritten()).sum()
    }

    pub(super) fn request_slots(&self, remaining: usize) -> usize {
        // The request budget already excludes dispatched ranges. Only
        // requests still waiting for admission need a credit from it.
        let active = self.running.iter().filter(|s| s.dispatched()).count();
        active + remaining.saturating_sub(2)
    }

    // The first response already had headers when its peers were dispatched.
    // Count its bytes in total throughput, but compare only peers that started together.
    fn peers(&self) -> &[Arc<SegmentActivity>] {
        &self.running[usize::from(self.first_open)..]
    }

    pub(super) fn waiting_for_peers(&self) -> bool {
        self.first_open && self.peers().iter().filter(|s| s.copied() != 0).count() < MIN_PEERS
    }

    pub(super) fn pace(&self, slow: bool) -> Pace {
        let group = self.peers();
        if group.len() < MIN_PEERS {
            return Pace::Unknown;
        }
        let mut moved: Vec<_> = group.iter().map(|a| a.copied()).collect();
        moved.sort_unstable();
        let first = moved[moved.len() / 4];
        let third = moved[moved.len() * 3 / 4];
        // A shared queue can synchronize a burst on most connections.
        // On a slow link, require agreement across the whole group.
        let (minimum, spread, tolerance) = if slow {
            (48 * 1024, moved[moved.len() - 1] - moved[0], first / 8)
        } else {
            (96 * 1024, third - first, first / 6)
        };
        if first < minimum {
            Pace::Unknown
        } else if spread <= tolerance {
            Pace::Uniform
        } else {
            Pace::Uneven
        }
    }

    pub(super) fn can_split(&self, now: Instant) -> bool {
        self.running.iter().any(|segment| {
            let ByteRange { start, end } = segment.remaining();
            (end - start) / 2 >= split_minimum(self.min_split(), segment.speed(now))
        })
    }

    pub(super) fn split(&self, now: Instant) -> Option<ByteRange> {
        let mut candidates: Vec<_> = self
            .running
            .iter()
            .map(|segment| {
                let range = segment.remaining();
                (segment, range, segment.speed(now))
            })
            .collect();
        let mut speeds: Vec<_> = candidates
            .iter()
            .filter_map(|(_, _, speed)| *speed)
            .collect();
        speeds.sort_by(f64::total_cmp);
        // Estimate unsampled segments using the same rate so their order follows size.
        let estimate = median(&speeds).unwrap_or(1.0);
        candidates.sort_by(|(_, a, v_a), (_, b, v_b)| {
            seconds(b, v_b.unwrap_or(estimate))
                .total_cmp(&seconds(a, v_a.unwrap_or(estimate)))
                .then(a.start.cmp(&b.start))
        });
        candidates.into_iter().find_map(|(segment, range, old)| {
            let new = median_peer(&speeds, old);
            let cut = cut(range.start, range.end, old, new, self.min_split())?;
            segment.split(cut)
        })
    }
}

// A new or restarted group still needs to warm up. Reserve the smallest
// endgame pieces for idle connections which are already warm.
pub(super) fn opening_minimum(base: u64, endgame: bool) -> u64 {
    minimum(base, endgame).max(base / 3)
}

pub(super) fn minimum(base: u64, endgame: bool) -> u64 {
    if endgame { base.min(64 * 1024) } else { base }
}

fn seconds(range: &ByteRange, speed: f64) -> f64 {
    (range.end - range.start) as f64 / speed
}

fn median_peer(speeds: &[f64], old: Option<f64>) -> Option<f64> {
    let Some(old) = old else {
        return median(speeds);
    };
    let mut peers = speeds.to_vec();
    peers.remove(peers.partition_point(|&speed| speed < old));
    median(&peers).or(Some(old))
}

fn median(speeds: &[f64]) -> Option<f64> {
    let middle = speeds.len() / 2;
    let upper = *speeds.get(middle)?;
    Some(if speeds.len().is_multiple_of(2) {
        (speeds[middle - 1] + upper) / 2.0
    } else {
        upper
    })
}

fn split_minimum(minimum: u64, speed: Option<f64>) -> u64 {
    minimum.max((speed.unwrap_or(0.0) * SEGMENT_TIME.as_secs_f64()) as u64)
}

fn cut(from: u64, end: u64, old: Option<f64>, new: Option<f64>, minimum: u64) -> Option<u64> {
    let remaining = end - from;
    let minimum = split_minimum(minimum, old);
    if remaining / 2 < minimum {
        return None;
    }
    let share = old.zip(new).map_or(0.5, |(old, new)| old / (old + new));
    let left = (remaining as f64 * share) as u64;
    Some(from + left.clamp(minimum, remaining - minimum))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/ranges/segments.rs"]
mod tests;
