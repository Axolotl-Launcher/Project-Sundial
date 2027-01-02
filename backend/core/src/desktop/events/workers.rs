// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::NonZeroU16;
use std::sync::{Arc, Mutex};

use axlauncher_event::{
    EventCategory, EventEnvelope, EventOrigin, EventPayload, EventScope, LifecyclePhase,
};
use axlauncher_observability::metric;
use axlauncher_worker::{
    LifecycleObserver, LifecycleSubscription, WorkerKind, WorkerLifecycle, WorkerState,
    subscribe_lifecycle,
};
use uuid::Uuid;

use super::DesktopEvents;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerEvent {
    pub kind: WorkerKind,
    pub worker: u64,
    pub state: WorkerState,
}

impl EventPayload for WorkerEvent {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Worker;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

impl WorkerEvent {
    pub const fn scope(self) -> EventScope {
        EventScope::Worker(Uuid::from_u64_pair(self.worker, self.kind.code()))
    }
}

pub(super) struct WorkerEvents {
    events: DesktopEvents,
    open: Mutex<bool>,
    subscription: Mutex<Option<LifecycleSubscription>>,
}

impl WorkerEvents {
    pub(super) fn install(events: DesktopEvents) -> Arc<Self> {
        let worker_events = Arc::new(Self {
            events,
            open: Mutex::new(true),
            subscription: Mutex::new(None),
        });
        let subscription = subscribe_lifecycle(worker_events.clone());
        *worker_events
            .subscription
            .lock()
            .expect("worker lifecycle subscription") = Some(subscription);
        worker_events
    }

    pub(super) fn close(&self) {
        *self.open.lock().expect("worker lifecycle intake") = false;
        if let Some(mut subscription) = self
            .subscription
            .lock()
            .expect("worker lifecycle subscription")
            .take()
        {
            subscription.close();
        }
    }
}

impl LifecycleObserver for WorkerEvents {
    fn observe(&self, lifecycle: WorkerLifecycle) {
        if !*self.open.lock().expect("worker lifecycle intake") {
            return;
        }
        let event = WorkerEvent {
            kind: lifecycle.kind,
            worker: lifecycle.worker,
            state: lifecycle.state,
        };
        record_worker_metric(&self.events, event);
        let envelope = EventEnvelope::new(event.scope(), EventOrigin::System, event);
        axlauncher_expected_discard::discard_expected(
            self.events.publish(envelope).ok_or(()),
            axlauncher_expected_discard::DiscardReason::EventPublishBestEffort,
        );
    }
}

fn record_worker_metric(events: &DesktopEvents, event: WorkerEvent) {
    let metrics = events.metrics();
    let (name, state) = match event.state {
        WorkerState::Spawn { .. } => (metric::WORKER_SPAWN, "spawn"),
        WorkerState::Ready => (metric::WORKER_READY, "ready"),
        WorkerState::Busy => (metric::WORKER_BUSY, "busy"),
        WorkerState::Idle => (metric::WORKER_IDLE, "idle"),
        WorkerState::Drain => (metric::WORKER_DRAIN, "drain"),
        WorkerState::Reap { clean: true } => (metric::WORKER_REAP_CLEAN, "reap-clean"),
        WorkerState::Reap { clean: false } => (metric::WORKER_REAP_DIRTY, "reap-dirty"),
        WorkerState::Crash => (metric::WORKER_CRASH, "crash"),
    };
    metrics.counter(name).inc();
    if matches!(event.state, WorkerState::Reap { .. }) {
        metrics.counter(metric::WORKER_REAP).inc();
    }
    if matches!(event.state, WorkerState::Busy | WorkerState::Idle) {
        tracing::debug!(
            worker_kind = ?event.kind,
            worker_id = event.worker,
            worker_state = state,
            "embedded worker lifecycle"
        );
        return;
    }
    tracing::info!(
        worker_kind = ?event.kind,
        worker_id = event.worker,
        worker_state = state,
        "embedded worker lifecycle"
    );
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/events/workers.rs"]
mod tests;
