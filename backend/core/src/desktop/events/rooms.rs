// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DesktopEvents, publish_reserved};
use axlauncher_accounts::rooms::Selection;
use axlauncher_event::{
    EventCategory, EventEnvelope, EventOrigin, EventPayload, EventScope, LifecyclePhase,
    Reservation,
};
use axlauncher_multiplayer::{Failure, Invite, Node, Probe, Probes, World, Worlds};
use std::{
    num::NonZeroU16,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tokio::sync::watch;
use uuid::Uuid;

const ROOM_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Preparing,
    DownloadingTerracotta,
    DownloadingSakura,
    Probing,
    Opening,
    Retrying(u8),
    Active,
    Degraded,
    Stopping,
    Failed,
}

#[derive(Default, Clone)]
pub struct Snapshot {
    pub phase: Phase,
    pub failure: Option<Failure>,
    pub nodes: Vec<Selection>,
    pub probes: Vec<Probe>,
    pub active: Option<Active>,
    pub cleanup: bool,
}

impl Snapshot {
    pub(in crate::desktop) fn refresh_status(&mut self, reachable: bool) {
        self.phase = if reachable {
            Phase::Active
        } else {
            Phase::Degraded
        };
    }
}

#[derive(Clone)]
pub enum Active {
    Guest { address: String },
    Terracotta { code: String, node: Option<Node> },
    Sakura { address: String, invitation: String },
}

impl Active {
    pub fn clipboard_text(&self) -> String {
        match self {
            Self::Guest { address } => address.clone(),
            Self::Terracotta { code, node } => match node {
                Some(node) => format!("{}#{code}", node.id),
                None => code.clone(),
            },
            Self::Sakura { invitation, .. } => Invite::sakura_code(invitation),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Changed {
    pub generation: Uuid,
    pub attempt: u64,
    pub phase: Phase,
    pub failure: Option<Failure>,
}
impl EventPayload for Changed {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::WITH_HANDLE_HOOKS;
    const CATEGORY: EventCategory = EventCategory::System;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

#[derive(Default)]
struct Slot {
    closed: bool,
    generation: Uuid,
    attempt: u64,
    stop: Option<watch::Sender<bool>>,
    snapshot: Snapshot,
}

#[derive(Default, Clone)]
pub(in crate::desktop) struct Registry {
    state: Arc<(Mutex<Slot>, Condvar)>,
    pub(in crate::desktop) probes: Probes,
}

impl Registry {
    fn lock(&self) -> MutexGuard<'_, Slot> {
        self.state.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(in crate::desktop) fn pending(&self) -> bool {
        self.lock().snapshot.cleanup
    }
    pub(in crate::desktop) fn snapshot(&self) -> Snapshot {
        self.lock().snapshot.clone()
    }
    pub(in crate::desktop) fn cancel(&self) {
        let mut slot = self.lock();
        if let Some(stop) = &slot.stop {
            stop.send_replace(true);
            slot.snapshot.phase = Phase::Stopping;
        }
    }
    pub(super) fn close(&self) {
        self.lock().closed = true;
        self.cancel();
    }
    pub(super) fn drain(&self) {
        let deadline = Instant::now() + ROOM_DRAIN_TIMEOUT;
        let mut guard = self.lock();
        while guard.stop.is_some() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                tracing::warn!(
                    timeout = ?ROOM_DRAIN_TIMEOUT,
                    "room attempt did not stop within the shutdown budget"
                );
                return;
            }
            let (next, _) = self
                .state
                .1
                .wait_timeout_while(guard, remaining, |s| s.stop.is_some())
                .unwrap_or_else(|e| e.into_inner());
            guard = next;
        }
    }
}

impl DesktopEvents {
    fn room_context(&self) -> Result<(Registry, Worlds, Reservation), Failure> {
        let reservation = self
            .try_reserve(EventScope::System)
            .map_err(|_| Failure::Busy)?;
        Ok((self.rooms.clone(), self.worlds.clone(), reservation))
    }

    pub(in crate::desktop) fn room_snapshot(&self) -> Snapshot {
        self.rooms.snapshot()
    }
    pub(in crate::desktop) fn room_pending(&self) -> bool {
        self.rooms.pending()
    }
    pub(in crate::desktop) fn stop_room(&self) {
        self.rooms.cancel()
    }
    pub(super) fn close_rooms(&self) {
        self.rooms.close()
    }
    pub(super) fn drain_rooms(&self) {
        self.rooms.drain()
    }
    pub(in crate::desktop) fn track_world(
        &self,
        marker: axlauncher_storage::GameMarker,
    ) -> axlauncher_multiplayer::Launch {
        self.worlds.track(marker)
    }
    /// Read-only discovery can run alongside node requests.
    pub fn discover_world(
        &self,
        reported: Option<NonZeroU16>,
        previous: Option<&World>,
    ) -> Result<World, Failure> {
        let worlds = self.worlds.clone();
        let previous = previous.cloned();
        self.runtime()
            .wait_background(async move { worlds.discover(reported, previous.as_ref()).await })
            .map_err(|_| Failure::Interrupted)?
    }
}

pub(in crate::desktop) struct Attempt {
    pub(in crate::desktop) registry: Registry,
    pub(in crate::desktop) worlds: Worlds,
    pub(in crate::desktop) events: DesktopEvents,
    pub(in crate::desktop) signal: watch::Receiver<bool>,
    generation: Uuid,
    terminal: Option<Reservation>,
}
impl Attempt {
    pub(in crate::desktop) fn begin(
        events: &DesktopEvents,
        probing: bool,
    ) -> Result<Attempt, Failure> {
        let (registry, worlds, terminal) = events.room_context()?;
        let mut slot = registry.lock();
        if slot.closed || slot.stop.is_some() {
            return Err(Failure::Busy);
        }
        let (stop, signal) = watch::channel(false);
        slot.stop = Some(stop);
        slot.attempt = slot.attempt.wrapping_add(1);
        slot.generation = Uuid::new_v4();
        slot.snapshot.failure = None;
        slot.snapshot.phase = if probing {
            slot.snapshot.probes.clear();
            Phase::Probing
        } else {
            Phase::Preparing
        };
        let generation = slot.generation;
        drop(slot);
        Ok(Attempt {
            registry,
            worlds,
            events: events.clone(),
            generation,
            signal,
            terminal: Some(terminal),
        })
    }

    pub(in crate::desktop) fn canceled(&self) -> bool {
        *self.signal.borrow()
    }
    pub(in crate::desktop) fn probed(&self, probe: Probe) {
        self.update(|view| view.probes.push(probe));
    }
    pub(in crate::desktop) fn activate(&self, active: Active) {
        self.update(|s| {
            s.phase = Phase::Active;
            s.active = Some(active);
        })
    }
    pub(in crate::desktop) fn update(&self, apply: impl FnOnce(&mut Snapshot)) {
        let mut slot = self.registry.lock();
        if slot.generation != self.generation || slot.stop.is_none() || self.canceled() {
            return;
        }
        apply(&mut slot.snapshot);
        let event = EventEnvelope::new(EventScope::System, EventOrigin::System, slot.change());
        drop(slot);
        self.events.publish(event);
    }
    pub(in crate::desktop) fn cleanup(&self, pending: bool) {
        let mut slot = self.registry.lock();
        if slot.generation == self.generation {
            slot.snapshot.cleanup = pending;
        }
    }
    pub(in crate::desktop) fn finish(&mut self, result: Result<(), Failure>) {
        let Some(terminal) = self.terminal.take() else {
            return;
        };
        let mut slot = self.registry.lock();
        if slot.generation != self.generation {
            return;
        }
        let view = &mut slot.snapshot;
        view.active = None;
        view.failure = result
            .err()
            .filter(|e| *e != Failure::Interrupted || !self.canceled());
        view.phase = if view.failure.is_some() {
            Phase::Failed
        } else {
            Phase::Idle
        };
        if view.failure == Some(Failure::Cleanup) {
            view.cleanup = true
        }
        let event = terminal.envelope(EventOrigin::System, slot.change(), None);
        publish_reserved(terminal, event);
        slot.stop = None;
        self.registry.state.1.notify_all();
    }
}
impl Drop for Attempt {
    fn drop(&mut self) {
        self.finish(Err(Failure::Interrupted))
    }
}
impl Slot {
    fn change(&self) -> Changed {
        Changed {
            generation: self.generation,
            attempt: self.attempt,
            phase: self.snapshot.phase,
            failure: self.snapshot.failure,
        }
    }
}
