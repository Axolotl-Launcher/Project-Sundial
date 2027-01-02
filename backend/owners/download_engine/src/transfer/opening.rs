// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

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

const PACE_STEP_FLOOR: std::time::Duration = Duration::from_millis(3);
const PACE_STEP_BUDGET: std::time::Duration = Duration::from_millis(200);
pub(crate) const FIRST: usize = 5;
pub(crate) const SECOND: usize = 9;
pub(crate) const PROBES: usize = 4;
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
        state.initial += usize::from(initial);
        self.peak.record(state.responding.max(state.initial));
        if state.width >= cap {
            return;
        }
        state.received += 1;
        let target = match state.responding {
            0..FIRST => FIRST,
            FIRST => FIRST + 1,
            6..SECOND => SECOND,
            n => (n + PROBES).min(n.next_power_of_two() + 1),
        };
        let next = if target > state.width {
            target
        } else if state.received >= state.width {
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
        let step = PACE_STEP_FLOOR.min(PACE_STEP_BUDGET / width);
        let burst = step * (PROBES as u32 - 1);
        let mut next = self.next_send.lock().await;
        let at = next.unwrap_or_else(Instant::now);
        if at > Instant::now() + burst {
            tokio::time::sleep_until(at - burst).await;
        }
        *next = Some(at.max(Instant::now()) + step);
    }
}

impl Slot {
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
        if short(self.plan.job.size) {
            return None;
        }
        let cap = || self.resources.cooldowns.cap_with_expiry(self.origin);
        cap()?;
        let host = self.host.acquire_capped(cap).await;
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
