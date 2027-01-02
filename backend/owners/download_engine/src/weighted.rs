// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Mutex;

use tokio::sync::watch;

pub(crate) struct WeightedConnections {
    state: Mutex<State>,
}

struct State {
    limit: usize,
    min_split: u64,
    next_id: u64,
    files: BTreeMap<u64, FileDemand>,
}

struct FileDemand {
    endgame: bool,
    remaining: Option<u64>,
    width: usize,
    active: usize,
    target: usize,
    changed: watch::Sender<usize>,
}

impl WeightedConnections {
    pub(crate) fn new(limit: usize, min_split: u64) -> Self {
        Self {
            state: Mutex::new(State {
                limit,
                min_split,
                next_id: 0,
                files: BTreeMap::new(),
            }),
        }
    }

    pub(crate) fn set_limit(&self, limit: usize) {
        self.rebalance(|state| state.limit = limit);
    }

    pub(crate) fn register(&self, remaining: Option<u64>, width: usize) -> FileShare<'_> {
        let changed = watch::Sender::new(0);
        let id = self.rebalance(|state| {
            let id = state.next_id;
            state.next_id += 1;
            state.files.insert(
                id,
                FileDemand {
                    endgame: false,
                    remaining,
                    width,
                    active: 0,
                    target: 0,
                    changed: changed.clone(),
                },
            );
            id
        });
        FileShare {
            pool: self,
            id,
            changed,
        }
    }

    fn rebalance<T>(&self, update: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state.lock().expect("file connection shares");
        let result = update(&mut state);
        state.allocate();
        state.files.values().for_each(FileDemand::publish_target);
        result
    }
}

impl State {
    fn allocate(&mut self) {
        let total_demand = self.files.values().fold(0usize, |sum, file| {
            sum.saturating_add(file.cap(self.min_split))
        });
        if total_demand <= self.limit {
            self.files
                .values_mut()
                .for_each(|file| file.target = file.cap(self.min_split));
            return;
        }

        let mut candidates = BinaryHeap::new();
        let mut admitted = 0;
        for (&id, file) in &mut self.files {
            file.target = usize::from(file.cap(self.min_split) > 0 && admitted < self.limit);
            admitted += file.target;
            candidates.extend(file.priority(id, self.min_split));
        }
        let mut slots = admitted..self.limit;
        while let Some((_, std::cmp::Reverse(id))) = slots.next().and_then(|_| candidates.pop()) {
            let file = self.files.get_mut(&id).expect("allocated file");
            file.target += 1;
            candidates.extend(file.priority(id, self.min_split));
        }
    }
}

impl FileDemand {
    fn publish_target(&self) {
        self.changed.send_if_modified(|published| {
            let increased = self.target > *published;
            *published = self.target;
            increased
        });
    }

    fn cap(&self, min_split: u64) -> usize {
        if self.width == 0 {
            return 0;
        }
        let min_split = if self.endgame {
            min_split.min(64 * 1024)
        } else {
            min_split
        };
        self.remaining.map_or(1, |remaining| {
            usize::try_from(remaining / min_split)
                .unwrap_or(usize::MAX)
                .clamp(1, self.width)
        })
    }

    fn priority(&self, id: u64, min_split: u64) -> Option<(u128, std::cmp::Reverse<u64>)> {
        (self.target > 0 && self.target < self.cap(min_split)).then(|| {
            let weight = u128::from(self.remaining.unwrap_or(1));
            let priority = (weight << 32) / (self.target as u128 + 1);
            (priority, std::cmp::Reverse(id))
        })
    }
}

pub(crate) struct FileShare<'a> {
    pool: &'a WeightedConnections,
    id: u64,
    changed: watch::Sender<usize>,
}

impl FileShare<'_> {
    pub(crate) fn set_endgame(&self, enabled: bool) {
        self.pool.rebalance(|state| {
            state
                .files
                .get_mut(&self.id)
                .expect("registered file")
                .endgame = enabled;
        });
    }
    pub(crate) fn set_remaining(&self, remaining: Option<u64>) {
        self.pool.rebalance(|state| {
            state
                .files
                .get_mut(&self.id)
                .expect("registered file")
                .remaining = remaining
        });
    }

    pub(crate) fn set_width(&self, width: usize) {
        self.pool.rebalance(|state| {
            state
                .files
                .get_mut(&self.id)
                .expect("registered file")
                .width = width
        });
    }

    pub(crate) fn target(&self) -> usize {
        *self.changed.borrow()
    }

    // no-trace: waits on share state owned by the download operation span
    pub(crate) async fn target_above(&self, active: usize) {
        axlauncher_expected_discard::discard_expected(
            self.changed
                .subscribe()
                .wait_for(|&target| target > active)
                .await,
            axlauncher_expected_discard::DiscardReason::WatchSenderGone,
        );
    }

    // no-trace: waits on share state owned by the download operation span
    pub(crate) async fn acquire(&self) -> ShareLease<'_> {
        let mut changed = self.changed.subscribe();
        while !self.try_acquire() {
            axlauncher_expected_discard::discard_expected(
                changed.changed().await,
                axlauncher_expected_discard::DiscardReason::WatchSenderGone,
            );
        }
        ShareLease(self)
    }

    fn try_acquire(&self) -> bool {
        let mut state = self.pool.state.lock().expect("file connection shares");
        let file = state.files.get_mut(&self.id).expect("registered file");
        if file.active >= file.target {
            return false;
        }
        file.active += 1;
        true
    }
}

impl Drop for FileShare<'_> {
    fn drop(&mut self) {
        self.pool.rebalance(|state| state.files.remove(&self.id));
    }
}

pub(crate) struct ShareLease<'a>(&'a FileShare<'a>);

impl Drop for ShareLease<'_> {
    fn drop(&mut self) {
        let mut state = self.0.pool.state.lock().expect("file connection shares");
        let file = state.files.get_mut(&self.0.id).expect("registered file");
        file.active -= 1;
        if file.active < file.target {
            file.changed.send_replace(file.target);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/weighted.rs"]
mod tests;
