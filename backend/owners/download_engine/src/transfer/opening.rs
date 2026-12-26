// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Validate an origin's capacity across concurrent files, ranges and backups.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axlauncher_network_spi::Network;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use url::Origin;

use super::{Admission, SegmentActivity, Transfer, TransferError};
use crate::resources::Shared;
use crate::retry::Accepted;

// One request beyond a full group tests the next step before releasing it.
const FIRST: usize = 5;
const SHORT: usize = 9;

#[derive(Default)]
pub(super) struct Origins(Shared<Origin, Window>);

struct Window {
    slots: Arc<Semaphore>,
    peak: Accepted,
    state: Mutex<State>,
}

struct State {
    width: usize,
    responding: usize,
    received: usize,
}

pub(super) struct Slot {
    window: Arc<Window>,
    _permit: OwnedSemaphorePermit,
    responding: bool,
    queued: bool,
}

impl Origins {
    async fn admit(&self, origin: &Origin, size: Option<u64>) -> Slot {
        self.0
            .get(origin.clone(), || Window::new(size))
            .acquire()
            .await
    }
}

impl Window {
    async fn acquire(self: Arc<Self>) -> Slot {
        let queued = self.slots.available_permits() == 0;
        let permit = self
            .slots
            .clone()
            .acquire_owned()
            .await
            .expect("private origin semaphore");
        Slot {
            window: self,
            _permit: permit,
            queued,
            responding: false,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn new(size: Option<u64>) -> Self {
        // A short object can finish before another TLS handshake completes.
        let width = if size.is_some_and(|n| n < crate::profile::MEDIUM) {
            SHORT
        } else {
            FIRST
        };
        Self {
            slots: Arc::new(Semaphore::new(width)),
            peak: Accepted::default(),
            state: Mutex::new(State {
                width,
                responding: 0,
                received: 0,
            }),
        }
    }

    fn accepted(&self) {
        let mut state = self.state();
        state.responding += 1;
        state.received += 1;
        self.peak.record(state.responding);
        let step = if state.responding == state.width {
            // A full first group only proves five requests are safe. Let
            // the sixth test the limit before releasing its three peers.
            match state.width {
                FIRST => 1,
                6 => SHORT - state.width,
                width => width - 1,
            }
        } else if state.received >= state.width {
            // Small bodies may be gone by the time their peers get headers.
            // Increase more slowly when only cumulative evidence is available.
            (state.width - 1).min(SHORT - 1)
        } else {
            return;
        };
        let add = step.min(Semaphore::MAX_PERMITS - state.width);
        state.received = 0;
        state.width += add;
        self.slots.add_permits(add);
    }

    fn observed(&self) -> Accepted {
        self.peak.clone()
    }
}

impl Slot {
    pub(super) fn received(&mut self) {
        self.responding = true;
        self.window.accepted();
    }

    pub(super) fn peak(&self) -> Accepted {
        self.window.observed()
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if self.responding {
            self.window.state().responding -= 1;
        }
    }
}

impl<Net: Network> Transfer<'_, Net> {
    /// Waits for every quota the request needs and charges its retry budget.
    pub(crate) async fn admit(
        &self,
        recovery: bool,
        activity: Option<&SegmentActivity>,
    ) -> Result<Admission<'_>, TransferError> {
        self.check_cooldown()?;
        let share = match self.share {
            Some(share) => Some(share.acquire().await),
            None => None,
        };
        let opening = if self.resources.cooldowns.cap(self.origin) != usize::MAX {
            None
        } else {
            let slot = self
                .resources
                .openings
                .admit(self.origin, self.plan.job.size)
                .await;
            self.signal.queued.store(slot.queued, Ordering::Relaxed);
            self.check_cooldown()?;
            Some(slot)
        };
        let host = self
            .host
            .acquire_capped(|| self.resources.cooldowns.cap_with_expiry(self.origin))
            .await;
        let asset = if self.asset {
            Some(self.resources.asset_requests.acquire().await)
        } else {
            None
        };
        let global = self.resources.connections.acquire(self.lane).await;
        self.check_cooldown()?;
        if recovery && !self.attempts.dispatch_recovery() {
            return Err(TransferError::RecoveryExhausted);
        }
        if let Some(activity) = activity {
            activity.mark_dispatched();
        }
        Ok(Admission {
            fresh_range: activity.is_some() && !recovery,
            _host: host,
            opening,
            _global: global,
            _asset: asset,
            _share: share,
        })
    }

    fn check_cooldown(&self) -> Result<(), TransferError> {
        if let Some((status, _)) = self.resources.cooldown(self.origin, Duration::ZERO) {
            return Err(TransferError::CoolingDown(status));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/transfer/opening.rs"]
mod tests;
