// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_download_spi::DEFAULT_FILE_CONNECTIONS;
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

#[derive(Default)]
pub(crate) struct Budget {
    segments: crate::watch::Rates,
    peers: std::sync::Mutex<PeerState>,
    requests: crate::retry::Requests,
    splits: OnceLock<Splits>,
    hedges: tokio::sync::Mutex<usize>,
    tail: tokio::sync::watch::Sender<bool>,
}

struct Splits {
    source: String,
    limit: usize,
    left: AtomicUsize,
    reclaim: AtomicUsize,
}

impl Splits {
    fn interrupted(&self) -> bool {
        self.reclaim.load(Relaxed) < self.limit
    }
}

#[derive(Default)]
struct PeerState {
    next: usize,
    rejected: std::collections::HashSet<String>,
    mixed: std::collections::HashSet<String>,
    whole: std::collections::HashSet<String>,
}
impl Budget {
    pub(crate) fn try_hedge(&self, range: bool) -> Option<tokio::sync::MutexGuard<'_, usize>> {
        let cap = match (range, self.closing()) {
            (false, _) => 2,
            (true, false) => 4,
            (true, true) => 8,
        };
        self.hedges.try_lock().ok().filter(|used| **used < cap)
    }

    pub(crate) fn update_tail(&self, active: usize, queue_empty: bool) {
        let tail = self.splits.get().is_some() && queue_empty && (1..=4).contains(&active);
        self.tail
            .send_if_modified(|state| std::mem::replace(state, tail) != tail);
    }

    fn closing(&self) -> bool {
        *self.tail.borrow()
    }

    pub(crate) fn completed_segment(&self, bytes: u64, elapsed: std::time::Duration) {
        self.segments.completed(bytes, elapsed);
    }

    pub(crate) fn has_fast_peer(&self) -> bool {
        self.segments.fast_peer()
    }

    pub(crate) async fn lagging(
        &self,
        signal: &crate::watch::Signal,
        segment: &super::SegmentActivity,
        same_source: bool,
    ) {
        crate::watch::lagging(
            &self.segments,
            signal,
            || segment.unwritten(),
            || self.closing(),
            same_source,
        )
        .await;
    }

    pub(crate) fn reserve_for_tail(&self) -> bool {
        self.splits.get().is_some()
            && !self.closing()
            && self.hedges.try_lock().is_ok_and(|n| (4..8).contains(&*n))
    }

    pub(crate) async fn wait_for_tail(&self) {
        // The sender lives for this entire attempt. Cancellation drops this wait with it.
        drop(self.tail.subscribe().wait_for(|&tail| tail).await);
    }

    pub(crate) fn unsplit(&self) -> bool {
        self.splits.get().is_none()
    }

    pub(crate) fn allow_splits(&self, url: &str, width: usize) {
        let limit = width.min(DEFAULT_FILE_CONNECTIONS).saturating_sub(1);
        self.splits.get_or_init(|| Splits {
            source: url.to_owned(),
            limit,
            left: AtomicUsize::new(limit),
            reclaim: AtomicUsize::new(limit),
        });
    }

    fn splits(&self, url: &str) -> Option<&Splits> {
        self.splits.get().filter(|s| s.source == url)
    }

    pub(crate) fn pause_splits(&self, url: &str, siblings: usize) {
        let Some(slots) = self.splits(url) else {
            return;
        };
        // A rejection cancels its siblings. Replace their slots in addition
        // to the unused ones. Each later wave can restore at most half as
        // many, so even repeated throttles cannot keep a transfer alive forever.
        let allowance = slots.reclaim.update(Relaxed, Relaxed, |n| n / 2);
        let cancelled = siblings.min(allowance);
        slots
            .left
            .update(Relaxed, Relaxed, |left| (left + cancelled).min(slots.limit));
    }

    // A long transfer can outlive the origin's cooldown. Its resumed
    // requests already fill the accepted window, even without split credit.
    pub(crate) fn interrupted(&self, url: &str) -> bool {
        self.splits(url).is_some_and(Splits::interrupted)
    }

    // Keep enough credit for every sibling if another request is rejected.
    // The rejected range itself can spend one ordinary recovery.
    pub(crate) fn recoverable_width(&self, url: &str, width: usize) -> usize {
        self.splits(url)
            .map_or(width, |slots| width.min(slots.reclaim.load(Relaxed) + 1))
    }

    pub(crate) fn resumed_slots(&self, url: &str) -> usize {
        self.splits(url)
            .filter(|slots| slots.interrupted())
            .map_or(0, |slots| slots.left.load(Relaxed))
    }

    pub(crate) fn take_split(&self, url: &str) -> bool {
        self.splits(url).is_some_and(|s| {
            s.left
                .try_update(Relaxed, Relaxed, |n| n.checked_sub(1))
                .is_ok()
        })
    }

    pub(crate) fn can_split(&self, url: &str) -> bool {
        self.splits(url).is_none_or(|s| s.left.load(Relaxed) > 0)
    }

    pub(crate) fn capacity(&self, url: &str) -> usize {
        let remaining = self.remaining(url);
        if remaining == 0 {
            return 0;
        }
        remaining + self.splits(url).map_or(0, |s| s.left.load(Relaxed))
    }
    pub(crate) fn begin_rescue(&self) {
        self.requests.begin_rescue();
    }
    pub(crate) fn remaining(&self, url: &str) -> usize {
        self.requests.remaining(url)
    }
    pub(crate) fn reserve(&self, url: &str) -> bool {
        !self.excluded(url) && self.requests.reserve(url)
    }
    pub(crate) fn split_slots(&self, url: &str) -> usize {
        self.requests.remaining(url).saturating_sub(2)
    }
    fn peers(&self) -> std::sync::MutexGuard<'_, PeerState> {
        self.peers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub(crate) fn start_attempt(&self) {
        let mut state = self.peers();
        state.next = 0;
        state.mixed.clear();
    }
    pub(crate) fn next_range(&self) -> usize {
        let mut state = self.peers();
        let index = state.next;
        state.next = index.wrapping_add(1);
        index
    }
    pub(crate) fn excluded(&self, url: &str) -> bool {
        self.peers().rejected.contains(url)
    }
    pub(crate) fn exclude(&self, url: &str) {
        self.peers().rejected.insert(url.to_owned());
    }
    pub(crate) fn contributed(&self, url: &str) {
        self.peers().mixed.insert(url.to_owned());
    }
    pub(crate) fn whole_only(&self, url: &str) -> bool {
        self.peers().whole.contains(url)
    }
    pub(crate) fn isolate(&self, url: &str) -> bool {
        let mut state = self.peers();
        let mixed = std::mem::take(&mut state.mixed);
        let ambiguous = !mixed.is_empty();
        state.whole.extend(mixed);
        state.whole.insert(url.to_owned());
        ambiguous
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/transfer/budget.rs"]
mod tests;
