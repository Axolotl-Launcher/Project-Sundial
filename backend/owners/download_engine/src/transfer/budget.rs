// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Default)]
pub(crate) struct Budget {
    peers: std::sync::Mutex<PeerState>,
    requests: crate::retry::Requests,
    hedges: tokio::sync::Mutex<usize>,
}

#[derive(Default)]
struct PeerState {
    next: usize,
    rejected: std::collections::HashSet<String>,
    mixed: std::collections::HashSet<String>,
    whole: std::collections::HashSet<String>,
}
impl Budget {
    pub(crate) fn try_hedge(&self) -> Option<tokio::sync::MutexGuard<'_, usize>> {
        self.hedges.try_lock().ok().filter(|used| **used < 2)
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
