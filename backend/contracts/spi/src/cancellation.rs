// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use tokio::sync::watch;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Pending,
    Cancelled,
    Committing,
}

#[derive(Clone)]
pub struct Cancellation(watch::Sender<Phase>);

impl Default for Cancellation {
    fn default() -> Self {
        Self(watch::Sender::new(Phase::Pending))
    }
}

impl Cancellation {
    pub fn cancel(&self) {
        self.try_cancel();
    }

    pub fn try_cancel(&self) -> bool {
        self.0.send_if_modified(Phase::cancel)
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.borrow().is_cancelled()
    }

    pub fn is_pending(&self) -> bool {
        self.0.borrow().is_pending()
    }

    pub fn is_saving(&self) -> bool {
        self.0.borrow().is_committing()
    }

    pub fn begin_commit(&self) -> bool {
        self.0.send_if_modified(Phase::begin_commit)
    }

    pub fn abort_commit(&self) -> bool {
        self.0.send_if_modified(Phase::abort_commit)
    }

    // no-trace: waits on cancellation state owned by the cancellable operation span
    pub async fn cancelled(&self) {
        axlauncher_expected_discard::discard_expected(
            self.0
                .subscribe()
                .wait_for(|state| state.is_cancelled())
                .await,
            axlauncher_expected_discard::DiscardReason::WatchSenderGone,
        );
    }
}

impl Phase {
    fn is_pending(self) -> bool {
        self == Self::Pending
    }

    fn is_cancelled(self) -> bool {
        self == Self::Cancelled
    }

    fn is_committing(self) -> bool {
        self == Self::Committing
    }

    fn cancel(&mut self) -> bool {
        self.transition(Self::Pending, Self::Cancelled)
    }

    fn begin_commit(&mut self) -> bool {
        self.transition(Self::Pending, Self::Committing)
    }

    fn abort_commit(&mut self) -> bool {
        self.transition(Self::Committing, Self::Pending)
    }

    fn transition(&mut self, expected: Self, next: Self) -> bool {
        if *self != expected {
            return false;
        }
        *self = next;
        true
    }
}
