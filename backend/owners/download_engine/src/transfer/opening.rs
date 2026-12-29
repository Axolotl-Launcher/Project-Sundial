// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Validate an origin's capacity across concurrent files, ranges and backups.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use axlauncher_network_spi::{DownloadProtocol, Network};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::time::Instant;
use url::Origin;

use super::{Admission, SegmentActivity, Transfer, TransferError};
use crate::resources::{Lease, Shared};
use crate::retry::Accepted;

/// Minimum pacing step for transfer openings.
const PACE_STEP_FLOOR: std::time::Duration = Duration::from_millis(3);
/// Pacing step budget for transfer openings.
const PACE_STEP_BUDGET: std::time::Duration = Duration::from_millis(200);
pub(crate) const FIRST: usize = 5;
pub(crate) const SECOND: usize = 9;
pub(crate) const PROBES: usize = 4;
// Prepare the rest of the first probe group, then overlap two to three
// round trips of TCP/TLS setup with one round trip for response headers.
pub(crate) const INITIAL_HANDSHAKES: usize = PROBES - 1;
pub(crate) const HANDSHAKES: usize = 10;

#[derive(Default)]
pub(super) struct Origins(Shared<Origin, Window>);

struct Window {
    opened: Instant,
    slots: Arc<Semaphore>,
    pipeline: Option<Pipeline>,
    peak: Accepted,
    state: Mutex<State>,
}

// A request that is preparing a connection already holds all the file,
// host and global quotas. Only this origin's send slot is deferred.
struct Pipeline {
    short: bool,
    requests: Arc<Semaphore>,
    probes: Arc<Semaphore>,
    next_send: tokio::sync::Mutex<Option<Instant>>,
    throttle: watch::Sender<u16>,
}

struct Request {
    _permit: OwnedSemaphorePermit,
    initial: bool,
}

struct State {
    width: usize,
    initial: usize,
    slow_open: bool,
    responding: usize,
    received: usize,
}

pub(super) struct Slot {
    window: Arc<Window>,
    _permit: OwnedSemaphorePermit,
    request: OnceLock<Request>,
    probe: Mutex<Option<OwnedSemaphorePermit>>,
    responding: AtomicBool,
    queued: bool,
    tiny: bool,
}

impl Origins {
    async fn admit(&self, origin: &Origin, size: Option<u64>, http1: bool) -> Slot {
        self.0
            .get(origin.clone(), || Window::new(size, http1))
            .acquire(crate::profile::tiny(size))
            .await
    }
}

async fn permit(slots: &Arc<Semaphore>) -> OwnedSemaphorePermit {
    slots
        .clone()
        .acquire_owned()
        .await
        .expect("private origin semaphore")
}

fn short(size: Option<u64>) -> bool {
    size.is_some_and(|n| n < crate::profile::MEDIUM)
}

impl Window {
    async fn acquire(self: Arc<Self>, tiny: bool) -> Slot {
        let queued = self.slots.available_permits() == 0;
        let permit = permit(&self.slots).await;
        Slot {
            window: self,
            _permit: permit,
            request: OnceLock::new(),
            probe: Mutex::default(),
            queued,
            tiny,
            responding: AtomicBool::new(false),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn new(size: Option<u64>, http1: bool) -> Self {
        // Short batches can finish before a second handshake. Start the
        // sixth request alongside the first five but hold the next group.
        let short = short(size);
        let width = FIRST + usize::from(short);
        let pipeline = (http1 || short).then(|| Pipeline {
            short,
            requests: Arc::new(Semaphore::new(width)),
            probes: Arc::new(Semaphore::new(PROBES)),
            next_send: tokio::sync::Mutex::default(),
            throttle: watch::Sender::new(0),
        });
        let ahead = if pipeline.is_some() {
            INITIAL_HANDSHAKES
        } else {
            0
        };
        Self {
            opened: Instant::now(),
            slots: Arc::new(Semaphore::new(width + ahead)),
            pipeline,
            peak: Accepted::default(),
            state: Mutex::new(State {
                width,
                initial: 0,
                slow_open: false,
                responding: 0,
                received: 0,
            }),
        }
    }

    fn accepted(&self, initial: bool, cap: usize) {
        let mut state = self.state();
        state.responding += 1;
        if initial && state.initial == 0 {
            state.slow_open = self.opened.elapsed() >= crate::profile::QUICK_OPEN;
        }
        // A tiny response may finish before the next successful header.
        // Count the requests sent together before the first reply. Later
        // sequential completions cannot increase this estimate.
        state.initial += usize::from(initial);
        self.peak.record(state.responding.max(state.initial));
        // Successful responses under a cap can confirm live capacity.
        // Banking them for a larger window would release the entire host
        // queue at once when the cap expires.
        if state.width >= cap {
            return;
        }
        state.received += 1;
        // The sixth request probes a common five-stream cap alone. After
        // that, keep only a few unconfirmed requests ahead of live bodies.
        // Probe one beyond each power of two before crossing it.
        let target = match state.responding {
            0..FIRST => FIRST,
            FIRST => FIRST + 1,
            6..SECOND => SECOND,
            n => (n + PROBES).min(n.next_power_of_two() + 1),
        };
        let next = if target > state.width {
            target
        } else if state.received >= state.width {
            // Once the first two groups have succeeded, fast short
            // responses may close before the next headers arrive. Open
            // two groups at a time while only a few bodies remain live.
            let short_batch = state.width >= SECOND
                && state.responding <= PROBES
                && self.pipeline.as_ref().is_some_and(|pipe| pipe.short);
            state.width + PROBES * (1 + usize::from(short_batch))
        } else {
            return;
        };
        let next = next.min(cap).min(Semaphore::MAX_PERMITS - HANDSHAKES);
        let add = self
            .pipeline
            .as_ref()
            .map_or(next - state.width, |pipe| pipe.grow(state.width, next));
        state.width = next;
        state.received = 0;
        self.slots.add_permits(add);
    }
}

impl Pipeline {
    fn grow(&self, width: usize, next: usize) -> usize {
        let added = next - width;
        self.requests.add_permits(added);
        if !self.short && width < SECOND && next >= SECOND {
            added + HANDSHAKES - INITIAL_HANDSHAKES
        } else {
            added
        }
    }

    async fn wait(
        &self,
        slot: &Slot,
        check: impl FnOnce() -> Result<(), TransferError>,
    ) -> Result<(), TransferError> {
        let mut throttle = self.throttle.subscribe();
        check()?;
        tokio::select! {
            biased;
            _ = throttle.changed() => Err(TransferError::CoolingDown(*throttle.borrow())),
            () = self.reserve(slot) => Ok(()),
        }
    }

    async fn reserve(&self, slot: &Slot) {
        let request = permit(&self.requests).await;
        if slot.tiny {
            self.pace(&slot.window).await;
        }
        // A body can finish before the next four response headers arrive.
        // Reusing its slot immediately can overshoot a socket limit when
        // the origin still counts the idle connection.
        if !self.short && slot.window.state().width >= SECOND {
            let probe = permit(&self.probes).await;
            *slot.probe.lock().unwrap_or_else(PoisonError::into_inner) = Some(probe);
        }
        slot.request.get_or_init(|| Request {
            _permit: request,
            initial: self.short && slot.window.state().initial == 0,
        });
    }

    async fn pace(&self, window: &Window) {
        let (slow_open, width) = {
            let state = window.state();
            (state.slow_open, state.width)
        };
        if !slow_open || width < SECOND {
            return;
        }
        let width = u32::try_from(width).unwrap_or(u32::MAX);
        // Tiny bodies can release a full window before a rejection gets
        // back. Spread sends over at most 200 ms per window, allowing
        // one probe group immediately after an idle period.
        let step = PACE_STEP_FLOOR.min(PACE_STEP_BUDGET / width);
        let burst = step * (PROBES as u32 - 1);
        // Only the head sleeps. Booking every deadline in advance would
        // release the whole queue together after a delayed timer.
        let mut next = self.next_send.lock().await;
        let at = next.unwrap_or_else(Instant::now);
        if at > Instant::now() + burst {
            tokio::time::sleep_until(at - burst).await;
        }
        *next = Some(at.max(Instant::now()) + step);
    }
}

impl Slot {
    // A pending HTTP/1.1 handshake bypasses the idle pool. On a fast
    // opening a body can finish before a new connection would be ready.
    // Keep overlapping handshakes on slower paths and after ramp-up.
    pub(super) fn prefer_pool(&self) -> bool {
        if self.window.pipeline.as_ref().is_none_or(|pipe| pipe.short)
            || self.window.opened.elapsed() >= crate::profile::QUICK_OPEN
        {
            return false;
        }
        let state = self.window.state();
        state.responding > 0 && state.width < SECOND
    }

    pub(super) async fn wait(
        &self,
        check: impl FnOnce() -> Result<(), TransferError>,
    ) -> Result<(), TransferError> {
        if let Some(pipe) = &self.window.pipeline {
            pipe.wait(self, check).await?;
        }
        Ok(())
    }

    pub(super) fn throttle(&self, status: u16) {
        if let Some(pipe) = &self.window.pipeline {
            pipe.throttle.send_replace(status);
        }
    }

    pub(super) fn received(&self, cap: usize) {
        self.responding.store(true, Ordering::Relaxed);
        self.window
            .accepted(self.request.get().is_some_and(|r| r.initial), cap);
        *self.probe.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub(super) fn peak(&self) -> Accepted {
        self.window.peak.clone()
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if *self.responding.get_mut() {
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
        let (host, opening) = if let Some(lease) = self.confirmed_host().await {
            (lease, None)
        } else {
            let slot = self
                .resources
                .openings
                .admit(
                    self.origin,
                    self.plan.job.size,
                    self.protocol == DownloadProtocol::Http1,
                )
                .await;
            self.signal.queued.store(slot.queued, Ordering::Relaxed);
            self.check_cooldown()?;
            let host = self
                .host
                .acquire_capped(|| self.resources.cooldowns.cap_with_expiry(self.origin))
                .await;
            (host, Some(Arc::new(slot)))
        };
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

    async fn confirmed_host(&self) -> Option<Lease> {
        // Keep small files behind the send window during recovery.
        if short(self.plan.job.size) {
            return None;
        }
        let cap = || self.resources.cooldowns.cap_with_expiry(self.origin);
        cap()?;
        let host = self.host.acquire_capped(cap).await;
        // The host queue can outlive the cap. Drop the lease before
        // rejoining the normal opening queue in that case.
        cap()?;
        Some(host)
    }

    pub(super) fn check_cooldown(&self) -> Result<(), TransferError> {
        if let Some((status, _)) = self.resources.cooldown(self.origin, Duration::ZERO) {
            return Err(TransferError::CoolingDown(status));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/transfer/opening.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/transfer/opening/pacing.rs"]
mod pacing_tests;
