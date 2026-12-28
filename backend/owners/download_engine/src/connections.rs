// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shares connection capacity between game downloads and modpack payloads.

pub(crate) mod window;

use std::num::NonZeroUsize;
use std::sync::{Mutex, MutexGuard, PoisonError};

use axlauncher_download_spi::DownloadPurpose;
use tokio::sync::{Mutex as AsyncMutex, Notify};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    Interactive,
    Regular,
    Modpack,
}

impl Lane {
    pub(crate) fn for_purpose(purpose: DownloadPurpose) -> Self {
        match purpose {
            DownloadPurpose::LoaderInstaller
            | DownloadPurpose::PackArchive
            | DownloadPurpose::ContentFile { batch: false } => Self::Interactive,
            DownloadPurpose::PackFile => Self::Modpack,
            _ => Self::Regular,
        }
    }

    const fn other(self) -> Self {
        match self {
            Self::Interactive => Self::Regular,
            Self::Regular => Self::Modpack,
            Self::Modpack => Self::Regular,
        }
    }
}

pub(crate) enum Sample {
    Bytes(u64),
    Complete(bool),
    Failure(Option<url::Origin>),
}

pub(crate) struct Connections {
    queues: [AsyncMutex<()>; 3],
    changed: Notify,
    state: Mutex<State>,
}

struct State {
    window: window::Window,
    active: usize,
    waiting: [bool; 3],
    next: Lane,
}

impl Connections {
    pub(crate) fn new(limit: NonZeroUsize) -> Self {
        Self {
            queues: Default::default(),
            changed: Notify::new(),
            state: Mutex::new(State {
                window: window::Window::new(limit.get()),
                active: 0,
                waiting: [false; 3],
                next: Lane::Regular,
            }),
        }
    }

    pub fn begin_assets(&self) {
        if self.state().window.begin_assets() {
            self.changed.notify_waiters();
        }
    }
    pub fn set_rate(&self, rate: Option<std::num::NonZeroU64>) {
        self.state().window.set_rate(rate);
        self.changed.notify_waiters();
    }
    pub fn observe(&self, sample: Sample) {
        let mut state = self.state();
        match sample {
            Sample::Bytes(count) => state.window.record_bytes(count),
            Sample::Complete(tiny) => state.window.record_complete(tiny),
            Sample::Failure(asset) => state.window.record_failure(asset),
        }
    }
    pub(crate) fn endgame(&self, lane: Lane) -> bool {
        let state = self.state();
        !state.waiting[lane as usize] && state.active * 2 < state.window.size
    }
    pub(crate) fn usage(&self) -> (usize, usize, usize) {
        let state = self.state();
        (state.active, state.window.cap, state.window.size)
    }

    pub(crate) fn set_limit(&self, limit: NonZeroUsize) {
        self.state().window.set_cap(limit.get());
        self.changed.notify_waiters();
    }

    pub(crate) async fn acquire(&self, lane: Lane) -> ConnectionLease<'_> {
        // Only each lane's FIFO head competes for the next shared slot.
        let _queue_head = self.queues[lane as usize].lock().await;
        let _head = QueueHead::new(self, lane);
        let mut changed = self.changed.notified();
        while !self.try_acquire(lane) {
            changed.await;
            changed = self.changed.notified();
        }
        ConnectionLease(self)
    }

    fn try_acquire(&self, lane: Lane) -> bool {
        let mut state = self.state();

        if state.active >= state.window.size {
            state.window.note_saturation();
            return false;
        }
        if lane != Lane::Interactive
            && (state.waiting[Lane::Interactive as usize]
                || state.next != lane && state.waiting[state.next as usize])
        {
            return false;
        }
        state.active += 1;
        if lane != Lane::Interactive {
            state.next = lane.other();
        }
        true
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct QueueHead<'a>(&'a Connections, Lane);

impl<'a> QueueHead<'a> {
    fn new(connections: &'a Connections, lane: Lane) -> Self {
        connections.state().waiting[lane as usize] = true;
        Self(connections, lane)
    }
}

impl Drop for QueueHead<'_> {
    fn drop(&mut self) {
        self.0.state().waiting[self.1 as usize] = false;
        self.0.changed.notify_waiters();
    }
}

pub(crate) struct ConnectionLease<'a>(&'a Connections);

impl Drop for ConnectionLease<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state();
        let active = state.active;
        state.active -= 1;
        let queued = state.waiting.contains(&true);
        state.window.evaluate(active, queued);
        drop(state);
        self.0.changed.notify_waiters();
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/connections.rs"]
mod tests;
