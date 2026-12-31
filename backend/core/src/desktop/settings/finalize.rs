// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use axlauncher_event::{Delivery, EventEnvelope, EventMetadata, Reservation, ReserveError};
use axlauncher_observability::{
    Metrics, OperationGuard, TraceContext, metric, operation_span, record_error,
};
use axlauncher_scheduler_backend::{DispatchObservation, Finalizer, SchedulerError};
use axlauncher_state::locations::{load_locations, update_locations};
use axlauncher_state::{self as state, SettingsOrigin};
use axlauncher_storage::DataDir;

use super::super::events::{
    DesktopEvents, EventView, RootEvents, event_trace, fatal_delivery, publish_reserved,
};
use super::command::{PreparedSettings, SettingsCommand, SettingsMutation};
use super::{
    SettingsChangeView, SettingsCommandError, SettingsCommitted, SettingsOutcome,
    SettingsRequestSettled, SettingsSnapshot,
};

pub(super) struct SettingsCommit {
    snapshot: SettingsSnapshot,
    view: SettingsChangeView,
    paths: DataDir,
}

pub(super) struct SettingsFinalizer {
    pub(super) data: DataDir,
    pub(super) root: Arc<RootEvents>,
    pub(super) events: DesktopEvents,
}

impl Finalizer<SettingsCommand> for SettingsFinalizer {
    type Slots = [Reservation; 2];
    type Committed = Option<SettingsCommit>;

    fn reserve(
        &self,
        command: &EventEnvelope<SettingsCommand>,
    ) -> Result<Self::Slots, SettingsCommandError> {
        Ok(self
            .events
            .try_reserve_pair(command.metadata().scope)
            .map_err(|error| match error {
                ReserveError::Closed => SchedulerError::Closed,
                ReserveError::TimedOut => SchedulerError::Busy,
            })?)
    }

    fn commit(
        &self,
        command: &EventEnvelope<SettingsCommand>,
        prepared: PreparedSettings,
    ) -> futures::future::BoxFuture<'_, Result<Self::Committed, SettingsCommandError>> {
        let paths = self.data.clone();
        let metrics = self.events.metrics();
        let trace = event_trace(*command.metadata()).child();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || observed_commit(paths, prepared, trace, &metrics))
                .await
                .map_err(|_| SettingsCommandError::Scheduler(SchedulerError::Interrupted))?
        })
    }

    fn publish(
        &self,
        slots: Self::Slots,
        command: &EventEnvelope<SettingsCommand>,
        outcome: Result<Self::Committed, SettingsCommandError>,
    ) -> (
        Delivery,
        Result<Option<EventView<SettingsCommitted>>, SettingsCommandError>,
    ) {
        let [state_slot, terminal_slot] = slots;
        let metadata = *command.metadata();
        let span = operation_span("settings.publish", event_trace(metadata).child());
        let _entered = span.enter();
        let result = outcome
            .map(|commit| commit.map(|commit| self.publish_state(state_slot, &metadata, commit)));
        let (outcome, version) = match &result {
            Ok(Some(state)) => (SettingsOutcome::Committed, state.metadata().state_version),
            Ok(None) => (SettingsOutcome::Unchanged, None),
            Err(error) => {
                record_error(&span, error_kind(error));
                (SettingsOutcome::Failed, None)
            }
        };
        tracing::info!(event_id = %metadata.id.as_uuid(), ?outcome, "settings request settled");
        let terminal = terminal_slot.envelope(
            metadata.origin,
            SettingsRequestSettled { outcome },
            Some(&metadata),
        );
        let terminal = match version {
            Some(version) => terminal.with_state_version(version),
            None => terminal,
        };
        (publish_reserved(terminal_slot, terminal), result)
    }

    fn observe(&self, observation: DispatchObservation) {
        tracing::debug!(
            event_id = %observation.event_id.as_uuid(),
            handlers = observation.handlers,
            stopped = observation.stopped,
            elapsed = ?observation.elapsed,
            "settings command dispatched"
        );
    }

    fn diverged(&self, command: &EventMetadata, reason: &str) -> ! {
        fatal_delivery(command, reason)
    }
}

impl SettingsFinalizer {
    fn publish_state(
        &self,
        slot: Reservation,
        command: &EventMetadata,
        commit: SettingsCommit,
    ) -> EventView<SettingsCommitted> {
        let version = self.root.advance_state_version();
        if matches!(
            commit.view,
            SettingsChangeView::DownloadLimits { .. } | SettingsChangeView::Doh(_)
        ) {
            self.apply_network_commit(command.scope, &commit.snapshot);
        }
        let event = slot
            .envelope(
                command.origin,
                SettingsCommitted {
                    change: commit.view,
                    snapshot: commit.snapshot,
                    paths: commit.paths.into(),
                },
                Some(command),
            )
            .with_state_version(version);
        drop(publish_reserved(slot, event.clone()));
        EventView::from(event)
    }

    fn apply_network_commit(
        &self,
        scope: axlauncher_event::EventScope,
        settings: &SettingsSnapshot,
    ) {
        self.events.apply_network_commit(scope, || {
            SettingsSnapshot::apply_network_settings(
                Some(settings),
                &self.events.session_drivers(),
            );
        });
    }
}

fn error_kind(error: &SettingsCommandError) -> &'static str {
    match error {
        SettingsCommandError::Scheduler(_) => "scheduler",
        SettingsCommandError::Settings(_) => "storage",
        SettingsCommandError::HeapEdit(_) => "heap_edit",
        SettingsCommandError::InvalidGameLanguage => "invalid_game_language",
    }
}

fn observed_commit(
    paths: DataDir,
    prepared: PreparedSettings,
    trace: TraceContext,
    metrics: &Metrics,
) -> Result<Option<SettingsCommit>, SettingsCommandError> {
    let operation = OperationGuard::new("settings.commit", trace);
    let result = {
        let _span = operation.enter();
        commit_settings(paths, prepared)
    };
    metrics
        .histogram(metric::STORAGE_DURATION)
        .observe(operation.elapsed());
    match &result {
        Ok(Some(_)) => metrics.counter(metric::STORAGE_COMMITS).inc(),
        Ok(None) => {}
        Err(_) => metrics.counter(metric::STORAGE_FAILURES).inc(),
    }
    if result.is_ok() {
        operation.success();
    }
    result
}

fn commit_settings(
    paths: DataDir,
    prepared: PreparedSettings,
) -> Result<Option<SettingsCommit>, SettingsCommandError> {
    let PreparedSettings { view, mutation } = prepared;
    match mutation {
        SettingsMutation::Roots(roots) => {
            let settings = state::load_settings(&paths)?;
            let written =
                update_locations(&paths, |locations| roots.apply(paths.clone(), locations))
                    .map_err(state::SettingsError::Locations)?;
            Ok(written.changed.then(|| SettingsCommit {
                snapshot: SettingsSnapshot::from_state(
                    settings.data,
                    settings.origin,
                    written.locations,
                ),
                view,
                paths,
            }))
        }
        SettingsMutation::Changes(changes) => commit_preferences(paths, view, |data| {
            for change in changes {
                data.apply_change(change);
            }
            Ok(())
        }),
        SettingsMutation::Heap { expected, memory } => commit_preferences(paths, view, |data| {
            data.replace_memory_if_current(expected, memory)
                .then_some(())
                .ok_or(state::SettingsError::ChangedMemory)
        }),
    }
}

fn commit_preferences(
    paths: DataDir,
    view: SettingsChangeView,
    edit: impl FnOnce(&mut state::SettingsData) -> Result<(), state::SettingsError>,
) -> Result<Option<SettingsCommit>, SettingsCommandError> {
    let locations = load_locations(&paths).map_err(state::SettingsError::Locations)?;
    let result = state::try_update_settings(&paths, edit)?;
    Ok(result.changed.then(|| SettingsCommit {
        snapshot: SettingsSnapshot::from_state(result.data, SettingsOrigin::Stored, locations),
        view,
        paths,
    }))
}
