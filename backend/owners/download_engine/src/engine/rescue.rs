// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Parked downloads release their lane registration and connection capacity.
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;
use tokio::sync::Notify;

/// Wait before a parked engine task is resumed.
const PARK_WAIT: std::time::Duration = Duration::from_secs(10);

#[derive(Default)]
pub(crate) struct LaneFiles {
    count: AtomicUsize,
    empty: Notify,
}
pub(crate) struct Active<'a>(&'a LaneFiles);
impl LaneFiles {
    pub(crate) fn enter(&self) -> Active<'_> {
        self.count.fetch_add(1, SeqCst);
        Active(self)
    }
    pub(crate) async fn park(&self) {
        let notified = self.empty.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.count.load(SeqCst) != 0 {
            tokio::select! {
                () = &mut notified => {},
                () = tokio::time::sleep(PARK_WAIT) => {},
            }
        }
    }
}
impl Drop for Active<'_> {
    fn drop(&mut self) {
        if self.0.count.fetch_sub(1, SeqCst) == 1 {
            self.0.empty.notify_waiters();
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/engine/rescue.rs"]
mod tests;
