// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;
use std::num::NonZeroU16;
use std::sync::mpsc as completion;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use axlauncher_event::{
    EventBus, EventCategory, EventEnvelope, EventOrigin, EventPayload, EventScope,
    LifecyclePhase,
};
use axlauncher_observability::{Metrics, metric};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc;

use super::observability::{
    DiagnosticSignal, Instrumentation, report_diagnostics, report_instrumentation,
};
use super::{DesktopEvents, workers};
use axlauncher_worker::Images;

const EXIT_TIMEOUT: Duration = Duration::from_secs(30);
const RUNTIME_STOP_TIMEOUT: Duration = Duration::from_secs(2);
const ACCOUNT_JOIN_TIMEOUT: Duration = Duration::from_secs(2);
const REPORTER_STOP_TIMEOUT: Duration = Duration::from_secs(2);

/// Completion of the ordered desktop drain and worker reaping.
pub struct DesktopShutdown {
    finished: completion::Receiver<()>,
    thread: JoinHandle<()>,
    deadline: Instant,
}

impl DesktopShutdown {
    fn start(work: impl FnOnce() + Send + 'static) -> Self {
        let deadline = Instant::now() + EXIT_TIMEOUT;
        let (finished, receive) = completion::channel();
        let thread = thread::spawn(move || {
            work();
            let _ = finished.send(());
        });
        Self {
            finished: receive,
            thread,
            deadline,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    pub fn join(self) -> Result<(), completion::RecvTimeoutError> {
        self.finished
            .recv_timeout(self.deadline.saturating_duration_since(Instant::now()))
    }

    /// Waits within the exit budget and records the result before log shutdown.
    pub fn finish(self) {
        match self.join() {
            Ok(()) => tracing::info!("desktop workers stopped"),
            Err(completion::RecvTimeoutError::Timeout) => {
                tracing::error!(timeout = ?EXIT_TIMEOUT, "desktop shutdown exceeded the exit budget");
            }
            Err(completion::RecvTimeoutError::Disconnected) => {
                tracing::error!("desktop shutdown reaper panicked");
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Boot,
    Config,
    Secrets,
    Storage,
    Accounts,
    ContentProviders,
    Ready,
    Shutdown,
}

impl Stage {
    const fn next(self) -> Option<Self> {
        Some(match self {
            Self::Boot => Self::Config,
            Self::Config => Self::Secrets,
            Self::Secrets => Self::Storage,
            Self::Storage => Self::Accounts,
            Self::Accounts => Self::ContentProviders,
            Self::ContentProviders => Self::Ready,
            Self::Ready => Self::Shutdown,
            Self::Shutdown => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageStatus {
    Ready,
    Deferred,
    Partial,
    Failed,
    Unavailable,
    Closing,
}

/// Observes a desktop stage. Pre-hook decisions apply to its dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleEvent {
    pub stage: Stage,
    pub status: StageStatus,
}

impl EventPayload for LifecycleEvent {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::new(
            axlauncher_event::Preprocessor::Apply(Self::validate_scope),
            axlauncher_event::Postprocessor::NoHandleChange,
        );
    const CATEGORY: EventCategory = EventCategory::System;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

impl LifecycleEvent {
    fn validate_scope(
        event: &EventEnvelope<Self>,
    ) -> Result<axlauncher_event::PreOutcome, axlauncher_event::CallbackError> {
        Ok(if event.metadata().scope == EventScope::System {
            axlauncher_event::PreOutcome::Continue
        } else {
            axlauncher_event::PreOutcome::Veto
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopEventStartupError {
    Runtime,
}

impl fmt::Display for DesktopEventStartupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("could not start the desktop event callback executor")
    }
}

impl std::error::Error for DesktopEventStartupError {}

/// Owns one desktop application's bus and its callback executor.
pub struct DesktopLifecycle {
    dispatch: Option<Dispatch>,
    events: DesktopEvents,
    worker_events: std::sync::Arc<workers::WorkerEvents>,
    next: Option<Stage>,
}

impl DesktopLifecycle {
    /// Starts dispatch and observes the desktop bootstrap.
    pub fn start() -> Result<Self, DesktopEventStartupError> {
        let mut lifecycle = Self::new()?;
        lifecycle.observe(Stage::Boot, StageStatus::Ready);
        Ok(lifecycle)
    }

    fn new() -> Result<Self, DesktopEventStartupError> {
        Self::with_dispatch(Dispatch::start())
    }

    fn with_dispatch(
        dispatch: Result<(Dispatch, DesktopEvents), DesktopEventStartupError>,
    ) -> Result<Self, DesktopEventStartupError> {
        let (dispatch, events) = dispatch?;
        let worker_events = workers::WorkerEvents::install(events.clone());
        Ok(Self {
            events,
            dispatch: Some(dispatch),
            worker_events,
            next: Some(Stage::Boot),
        })
    }

    pub fn events(&self) -> DesktopEvents {
        self.events.clone()
    }

    /// Observes each startup stage once in bootstrap order.
    pub fn observe(&mut self, stage: Stage, status: StageStatus) {
        if stage == Stage::Shutdown || self.next != Some(stage) {
            return;
        }
        self.next = stage.next();
        let _span =
            tracing::info_span!("desktop.lifecycle", stage = ?stage, status = ?status).entered();
        self.events()
            .metrics()
            .counter(metric::DESKTOP_LIFECYCLE)
            .inc();
        tracing::info!("desktop stage observed");
        self.events().publish(notification(stage, status));
    }

    /// Closes admission and stops workers while final reserved events can still drain.
    pub fn begin_shutdown(&mut self) -> Option<DesktopShutdown> {
        self.shutdown_with(|_| {}, Images::begin_shutdown, |workers| workers.reap())
    }

    fn shutdown_with<T: Send + 'static>(
        &mut self,
        after_flush: impl FnOnce(&EventBus) + Send + 'static,
        begin_workers: impl FnOnce() -> T,
        reap_workers: impl FnOnce(T) + Send + 'static,
    ) -> Option<DesktopShutdown> {
        self.next.take()?;
        self.events()
            .metrics()
            .counter(metric::DESKTOP_SHUTDOWN)
            .inc();
        tracing::info!("desktop shutdown requested");
        self.events.close_commands();
        self.events.run_shutdown_hooks();
        self.events.close_background();
        self.worker_events.close();
        self.events.close_downloads();
        self.events.close_content();
        let dispatch = self.dispatch.take().expect("active desktop event runtime");
        self.events.close_rooms();
        let workers = begin_workers();
        dispatch.close();
        Some(DesktopShutdown::start(move || {
            dispatch.drain(after_flush);
            reap_workers(workers);
        }))
    }
}

impl Drop for DesktopLifecycle {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown_with(|_| {}, || (), |()| {}) {
            shutdown.finish();
        }
    }
}

fn join_accounts(thread: Option<JoinHandle<()>>) {
    let Some(thread) = thread else {
        return;
    };
    let (done, wait) = completion::channel();
    let watcher = thread::Builder::new()
        .name("accounts-join".into())
        .spawn(move || {
            let failed = thread.join().is_err();
            let _ = done.send(failed);
        });
    if let Err(error) = watcher {
        tracing::error!(%error, "could not start account service join watcher");
        return;
    }
    match wait.recv_timeout(ACCOUNT_JOIN_TIMEOUT) {
        Ok(true) => tracing::error!("Account service failed during shutdown"),
        Ok(false) => {}
        Err(completion::RecvTimeoutError::Timeout) => {
            tracing::warn!(
                timeout = ?ACCOUNT_JOIN_TIMEOUT,
                "account service did not stop within the shutdown budget"
            );
        }
        Err(completion::RecvTimeoutError::Disconnected) => {
            tracing::error!("account service join watcher stopped unexpectedly");
        }
    }
}
struct Dispatch {
    runtime: Runtime,
    bus: EventBus,
    events: DesktopEvents,
    reporter: tokio::task::JoinHandle<()>,
    instrumentation_reporter: tokio::task::JoinHandle<()>,
}

impl Dispatch {
    fn start() -> Result<(Self, DesktopEvents), DesktopEventStartupError> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("axlauncher-events")
            .enable_all()
            .build()
            .map_err(|_| DesktopEventStartupError::Runtime)?;
        let metrics = Metrics::global();
        let (signals, signals_rx) = mpsc::channel(64);
        let instrumentation = Instrumentation::new(metrics, signals);
        let (bus, diagnostics) = {
            let _runtime = runtime.enter();
            super::observability::start_bus(instrumentation.clone())
                .map_err(|_| DesktopEventStartupError::Runtime)?
        };
        let events =
            DesktopEvents::with_instrumentation(bus.clone(), runtime.handle(), instrumentation);
        let reporter = runtime.spawn(report_diagnostics(diagnostics));
        let instrumentation_reporter =
            runtime.spawn(report_instrumentation(signals_rx, events.clone()));
        Ok((
            Self {
                runtime,
                bus,
                events: events.clone(),
                reporter,
                instrumentation_reporter,
            },
            events,
        ))
    }

    fn close(&self) {
        super::observability::cancel(&self.events);
        crate::desktop::bootstrap::cancel(&self.events);
        crate::desktop::content_catalog::cancel(&self.events);
        let shutdown = notification(Stage::Shutdown, StageStatus::Closing);
        let _ = self.bus.close_with(shutdown);
    }

    fn drain(self, after_flush: impl FnOnce(&EventBus)) {
        let Self {
            runtime,
            bus,
            events,
            reporter,
            instrumentation_reporter,
        } = self;
        super::observability::shutdown(&events);
        crate::desktop::bootstrap::shutdown(&events);
        crate::desktop::content_catalog::shutdown(&events);
        tracing::debug!("draining desktop rooms and accounts");
        // An interrupted room can need account credentials to reconcile its tunnel.
        events.drain_rooms();
        join_accounts(events.stop_accounts());
        tracing::debug!("draining desktop commands and events");
        let drain_events = events.clone();
        let drain_bus = bus.clone();
        runtime.block_on(async move {
            drain_events.drain_commands().await;
            drain_bus.shutdown().await;
            match tokio::time::timeout(REPORTER_STOP_TIMEOUT, reporter).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    tracing::error!(%error, "desktop event diagnostics reporter failed");
                }
                Err(_) => {
                    tracing::warn!(
                        timeout = ?REPORTER_STOP_TIMEOUT,
                        "desktop event diagnostics reporter did not stop within the shutdown budget"
                    );
                }
            }
            instrumentation_reporter.abort();
        });
        after_flush(&bus);
        crate::desktop::content_catalog::terminal();
        tracing::debug!("stopping the desktop runtime");
        let deadline = Instant::now() + RUNTIME_STOP_TIMEOUT;
        let desktop = events.runtime();
        let drained = runtime.block_on(async {
            tokio::time::timeout_at(deadline.into(), desktop.drain_local_reads()).await
        });
        if drained.is_ok() {
            runtime.shutdown_timeout(deadline.saturating_duration_since(Instant::now()));
            return;
        }
        tracing::warn!("deferring desktop runtime shutdown until local readers leave");
        // A caller may still be inside a blocking poll and need the runtime when it resumes.
        drop(thread::spawn(move || {
            runtime.block_on(desktop.drain_local_reads());
            runtime.shutdown_background();
        }));
    }
}

fn notification(stage: Stage, status: StageStatus) -> EventEnvelope<LifecycleEvent> {
    EventEnvelope::new(
        EventScope::System,
        EventOrigin::System,
        LifecycleEvent { stage, status },
    )
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/events/lifecycle.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/events/lifecycle/exit_budget.rs"]
mod exit_budget_tests;
