use std::num::NonZeroU16;

use axlauncher_event::{
    EventCategory, EventEnvelope, EventOrigin, EventPayload, EventScope, LifecyclePhase,
};
use axlauncher_scheduler_backend::{Reply, SchedulerError};

use crate::desktop::events::DesktopEvents;

#[derive(Debug, thiserror::Error)]
pub enum InstanceCommandError {
    #[error(transparent)]
    Scheduler(#[from] SchedulerError),
    #[error("{0}")]
    Edit(String),
    #[error("This instance is linked to a modpack. Unlink it before turning off isolation.")]
    Linked,
    #[error("The export destination already exists.")]
    DestinationExists,
}

#[derive(Clone, Copy)]
pub struct InstanceRequestSettled {
    succeeded: bool,
}

impl InstanceRequestSettled {
    pub fn succeeded(&self) -> bool {
        self.succeeded
    }
}

impl EventPayload for InstanceRequestSettled {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Instance;
    const PHASE: LifecyclePhase = LifecyclePhase::Completed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

#[derive(Clone, Copy)]
struct TreeRequest;

impl EventPayload for TreeRequest {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Instance;
    const PHASE: LifecyclePhase = LifecyclePhase::Requested;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

pub(super) fn submit<T: Send + 'static>(
    events: &DesktopEvents,
    scope: EventScope,
    commit: impl FnOnce() -> Result<T, InstanceCommandError> + Send + 'static,
) -> Reply<T, InstanceCommandError> {
    submit_traced(events, scope, move |_| commit())
}

pub(super) fn submit_traced<T: Send + 'static>(
    events: &DesktopEvents,
    scope: EventScope,
    commit: impl FnOnce(axlauncher_observability::TraceContext) -> Result<T, InstanceCommandError>
    + Send
    + 'static,
) -> Reply<T, InstanceCommandError> {
    let request = EventEnvelope::new(scope, EventOrigin::User, TreeRequest);
    let trace = request.metadata().trace;
    let context = axlauncher_observability::TraceContext::from_parts(
        trace.trace_id,
        trace.span_id,
        trace.parent_span_id,
    );
    events.commit(
        *request.metadata(),
        move || commit(context.child()),
        |result| InstanceRequestSettled {
            succeeded: result.is_ok(),
        },
    )
}

pub(super) fn edit_error(error: impl std::fmt::Display) -> InstanceCommandError {
    InstanceCommandError::Edit(error.to_string())
}
