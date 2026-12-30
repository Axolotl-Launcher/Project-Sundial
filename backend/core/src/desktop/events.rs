// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The desktop process's event context and lifecycle.

use std::collections::HashMap;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axlauncher_event::{
    Delivery, EventBus, EventEnvelope, EventMetadata, Reservation, TraceRecord,
};
use axlauncher_observability::{HookRegistry, Metrics};
use axlauncher_scheduler_backend::{BackendScheduler, Limits, Reply, SchedulerError};
use tokio::{runtime::Handle, sync::OwnedMutexGuard};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use self::content::{ContentTasks, DirectoryHold, FOLDER_RELEASE_TIMEOUT};
use self::pipeline::command_pipeline;
use super::composition::DesktopDrivers;
use super::downloads::DownloadCenter;

pub(super) mod accounts;
mod completion;
pub mod content;
mod delivery;
mod launch_access;
mod lifecycle;
mod observability;
pub(super) use observability::trace;
mod pipeline;
pub(super) mod rooms;
mod roots;
mod shutdown;
mod subscription;
mod workers;

pub use axlauncher_event::{EventId, EventOrigin, EventPayload, EventScope, ReserveError};
pub use completion::RequestCompletion;
pub(crate) use delivery::delivery_gap;
pub use delivery::fatal_delivery;
pub(super) use delivery::publish_reserved;
use delivery::publish_terminal;
pub use lifecycle::{
    DesktopEventStartupError, DesktopLifecycle, DesktopShutdown, LifecycleEvent, Stage, StageStatus,
};
use observability::Instrumentation;
pub use observability::{DiagnosticKind, InstrumentationEvent};
use roots::EventRoot;
pub use roots::RootScope;
pub(super) use roots::{InstanceCommitOrder, RootEvents};
pub(in crate::desktop) use shutdown::ShutdownHook;
pub use subscription::{EventView, ScopedSubscription, UiDelivery};
pub use workers::WorkerEvent;

/// An application-owned event context shared by desktop services.
#[derive(Clone)]
pub struct DesktopEvents {
    drivers: DesktopDrivers,
    subscriber: Option<Uuid>,
    rooms: rooms::Registry,
    worlds: axlauncher_multiplayer::Worlds,
    accounts: axlauncher_accounts::AccountRuntime,
    bus: EventBus,
    downloads: DownloadCenter,
    network_root: Arc<Mutex<Option<EventScope>>>,
    runtime: super::DesktopRuntime,
    roots: Arc<Mutex<HashMap<EventRoot, Arc<RootEvents>>>>,
    content: Arc<ContentTasks>,
    instrumentation: Arc<Instrumentation>,
    commands: BackendScheduler,
    shutdown_hooks: Arc<Mutex<HashMap<Uuid, Box<dyn Fn() + Send + Sync>>>>,
    services_shutdown: CancellationToken,
}

const ADMISSION_TIMEOUT: Duration = Duration::from_secs(5);
const COMMAND_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);
const REPORTER_STOP_TIMEOUT: Duration = Duration::from_secs(2);

impl DesktopEvents {
    #[cfg(test)]
    pub(crate) fn with_bus(bus: EventBus, runtime: &Handle) -> Self {
        let (signals, _receiver) = tokio::sync::mpsc::channel(1);
        Self::with_instrumentation(
            bus,
            runtime,
            Instrumentation::new(Metrics::default(), signals),
            DesktopDrivers::desktop(),
        )
    }
    pub(in crate::desktop::events) fn with_instrumentation(
        bus: EventBus,
        runtime: &Handle,
        instrumentation: Arc<Instrumentation>,
        drivers: DesktopDrivers,
    ) -> Self {
        let desktop = super::DesktopRuntime::with_dns(runtime, drivers.dns_handle());
        let clock = drivers.clone();
        Self {
            subscriber: None,
            rooms: rooms::Registry::default(),
            worlds: axlauncher_multiplayer::Worlds::default(),
            accounts: axlauncher_accounts::AccountRuntime::default(),
            commands: BackendScheduler::with_clock(runtime.clone(), Limits::default(), move || {
                clock.monotonic_now()
            }),
            downloads: DownloadCenter::new(bus.clone(), &desktop, drivers.clone()),
            drivers,
            network_root: Arc::default(),
            bus,
            runtime: desktop,
            roots: Arc::default(),
            content: Arc::new(ContentTasks::new()),
            instrumentation,
            shutdown_hooks: Arc::default(),
            services_shutdown: CancellationToken::new(),
        }
    }

    pub(in crate::desktop) fn session_drivers(&self) -> DesktopDrivers {
        self.drivers.clone()
    }

    /// The shared runtime that drives desktop services.
    pub fn runtime(&self) -> crate::desktop::DesktopRuntime {
        self.runtime.clone()
    }

    fn close_background(&self) {
        self.cancel_services();
        self.runtime.close_background();
    }

    // no-trace: cancellation token accessor; lifecycle shutdown logs the transition.
    /// The cancellation signal shared by desktop services with in-flight work.
    pub(crate) fn services_shutdown(&self) -> CancellationToken {
        self.services_shutdown.clone()
    }

    // no-trace: synchronous cancellation signal; lifecycle shutdown owns the span.
    /// Cancels service-owned work without waiting for it to finish.
    pub(crate) fn cancel_services(&self) {
        self.services_shutdown.cancel();
    }

    pub(in crate::desktop) fn command_pipeline<C, F>(
        &self,
        finalizer: F,
        options: axlauncher_event::CallbackOptions,
        handler: impl axlauncher_scheduler_backend::Handler<C>,
    ) -> axlauncher_scheduler_backend::Pipeline<C, F>
    where
        C: axlauncher_scheduler_backend::Command,
        F: axlauncher_scheduler_backend::Finalizer<C>,
    {
        command_pipeline(&self.commands, finalizer, options, handler)
    }

    pub(super) fn query<Q, T, E, F>(
        &self,
        query: EventEnvelope<Q>,
        options: axlauncher_event::CallbackOptions,
        read: impl FnOnce(Q) -> F + Send + 'static,
    ) -> Reply<T, E>
    where
        Q: EventPayload + Clone,
        T: Send + 'static,
        E: From<SchedulerError> + Send + 'static,
        F: Future<Output = Result<T, E>> + Send,
    {
        self.commands.query(query, options, read)
    }

    /// Reserves, runs and settles a single blocking write inside its scope's lane.
    pub(super) fn commit<T, E, Terminal>(
        &self,
        cause: EventMetadata,
        write: impl FnOnce() -> Result<T, E> + Send + 'static,
        terminal: impl FnOnce(&Result<T, E>) -> Terminal + Send + 'static,
    ) -> Reply<T, E>
    where
        T: Send + 'static,
        E: From<SchedulerError> + Send + 'static,
        Terminal: EventPayload,
    {
        let events = self.clone();
        self.commands.commit(&cause, async move {
            let slot = events
                .try_reserve(cause.scope)
                .map_err(|error| match error {
                    ReserveError::Closed => SchedulerError::Closed,
                    ReserveError::TimedOut => SchedulerError::Busy,
                })?;
            let result = tokio::task::spawn_blocking(write)
                .await
                .unwrap_or_else(|_| Err(SchedulerError::Interrupted.into()));
            events
                .publish_terminal(slot, &cause, terminal(&result))
                .await;
            result
        })
    }

    pub(super) async fn publish_terminal<E: EventPayload>(
        &self,
        slot: Reservation,
        cause: &EventMetadata,
        payload: E,
    ) {
        publish_terminal(slot, cause, payload).await;
    }

    pub(super) fn spawn_cleanup(&self, task: impl Future<Output = ()> + Send + 'static) {
        drop(self.runtime.spawn(task));
    }

    fn content_context(&self) -> (EventBus, Arc<ContentTasks>, DownloadCenter) {
        (
            self.bus.clone(),
            Arc::clone(&self.content),
            self.download_center(),
        )
    }

    pub(in crate::desktop) fn close_commands(&self) {
        self.commands.close();
    }

    pub(in crate::desktop) async fn drain_commands(&self) {
        self.commands.drained(COMMAND_DRAIN_TIMEOUT).await;
    }

    pub fn download_center(&self) -> DownloadCenter {
        self.downloads.clone()
    }

    pub(super) fn activate_network_settings(
        &self,
        root: &RootEvents,
        version: Option<NonZeroU64>,
        apply: impl FnOnce(),
    ) -> bool {
        let mut active = self
            .network_root
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if version < root.state_version() {
            return false;
        }
        apply();
        *active = Some(root.scope().event_scope());
        true
    }

    pub(super) fn apply_network_commit(&self, scope: EventScope, apply: impl FnOnce()) {
        let active = self
            .network_root
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if active.is_none_or(|active| active == scope) {
            apply();
        }
    }

    pub(super) fn begin_download(
        &self,
        kind: super::downloads::DownloadTaskKind,
        label: &str,
        stages: &[super::downloads::StageKind],
    ) -> Result<super::downloads::TaskOwner, super::downloads::DownloadsClosed> {
        self.downloads.begin(kind, label, stages)
    }

    fn close_downloads(&self) {
        self.downloads.close();
    }

    fn close_content(&self) {
        self.content.close();
    }

    pub(super) fn release_content(&self, directory: &Path) -> std::io::Result<DirectoryHold> {
        self.content.release(directory, FOLDER_RELEASE_TIMEOUT)
    }

    pub(super) fn reserve_launch(
        &self,
        directory: &Path,
    ) -> Result<(Reservation, DirectoryHold), ReserveError> {
        let terminal = self.try_reserve(EventScope::System)?;
        Ok((terminal, self.content.hold_running(directory)?))
    }

    #[cfg(test)]
    pub(super) fn content_tasks(&self) -> &Arc<ContentTasks> {
        &self.content
    }

    pub(super) fn root_events(&self, path: &Path) -> Arc<RootEvents> {
        self.events_for_root(EventRoot::Data(path.to_path_buf()))
    }

    pub(super) fn account_runtime(&self) -> axlauncher_accounts::AccountRuntime {
        self.accounts.clone()
    }
    pub(super) fn stop_accounts(&self) -> Option<std::thread::JoinHandle<()>> {
        self.accounts.shutdown()
    }

    pub(super) fn account_events(&self, home: Option<&Path>) -> Arc<RootEvents> {
        self.events_for_root(EventRoot::Accounts(home.map(Path::to_owned)))
    }
    pub(super) fn profile_events(&self, path: &Path) -> Arc<RootEvents> {
        self.events_for_root(EventRoot::Profiles(path.to_path_buf()))
    }

    fn events_for_root(&self, root: EventRoot) -> Arc<RootEvents> {
        let mut roots = self.roots.lock().expect("desktop event roots");
        Arc::clone(
            roots
                .entry(root)
                .or_insert_with(|| Arc::new(RootEvents::new())),
        )
    }

    pub fn metrics(&self) -> Metrics {
        self.instrumentation.metrics()
    }

    pub fn hooks(&self) -> HookRegistry {
        self.instrumentation.hooks()
    }

    /// A snapshot of the current bounded dispatch diagnostics.
    pub fn trace(&self) -> Vec<TraceRecord> {
        self.bus.trace()
    }

    pub(super) fn publish<E: EventPayload>(&self, event: EventEnvelope<E>) -> Option<Delivery> {
        self.bus.try_publish(event).ok()
    }

    pub(super) fn reserve(&self, scope: EventScope) -> Result<Reservation, ReserveError> {
        self.bus.reserve(scope, ADMISSION_TIMEOUT)
    }

    pub(super) fn reserve_pair(&self, scope: EventScope) -> Result<[Reservation; 2], ReserveError> {
        self.bus.reserve_pair(scope, ADMISSION_TIMEOUT)
    }

    pub(super) fn try_reserve(&self, scope: EventScope) -> Result<Reservation, ReserveError> {
        self.bus.reserve(scope, Duration::ZERO)
    }

    pub(super) fn try_reserve_pair(
        &self,
        scope: EventScope,
    ) -> Result<[Reservation; 2], ReserveError> {
        self.bus.reserve_pair(scope, Duration::ZERO)
    }

    pub(super) async fn order_account_commits(
        &self,
        root: &RootEvents,
    ) -> Result<OwnedMutexGuard<()>, ReserveError> {
        self.runtime
            .timeout(ADMISSION_TIMEOUT, root.account_commit().lock_owned())
            .await
            .map_err(|_| ReserveError::TimedOut)
    }
}

pub(super) async fn join_reporter(reporter: tokio::task::JoinHandle<()>) {
    match tokio::time::timeout(REPORTER_STOP_TIMEOUT, reporter).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::error!(%error, "desktop event diagnostics reporter failed"),
        Err(_) => tracing::warn!(
            timeout = ?REPORTER_STOP_TIMEOUT,
            "desktop event diagnostics reporter did not stop within the shutdown budget"
        ),
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/desktop/events/publish.rs"]
mod publish_tests;
