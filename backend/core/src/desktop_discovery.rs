use std::{num::NonZeroU16, time::Duration};

use axlauncher_event::{
    CallbackOptions, EventCategory, EventEnvelope, EventOrigin, EventPayload, EventScope,
    LifecyclePhase,
};
use axlauncher_scheduler_backend::{Reply, SchedulerError};
use uuid::Uuid;

use super::content_catalog::{Lookup, Query, read_lookup};
use super::data::DataRoot;
use super::events::DesktopEvents;

/// Timeout for desktop content catalog queries.
const CONTENT_CATALOG_TIMEOUT: std::time::Duration = Duration::from_secs(30);

// no-trace: submits a traced desktop event query; the event pipeline owns the operation span.
/// Catalog requests release their work when the view cancels.
pub fn lookup(
    events: &DesktopEvents,
    paths: Option<DataRoot>,
    query: Query,
    cancelled: impl Future<Output = ()> + Send + 'static,
) -> Reply<Lookup, LookupError> {
    let envelope = EventEnvelope::new(
        EventScope::Installation(Uuid::new_v4()),
        EventOrigin::User,
        LookupRequest { paths, query },
    );
    let options = CallbackOptions::new("content-catalog", 0, CONTENT_CATALOG_TIMEOUT);
    let stop = events.services_shutdown();
    let cancelled = async move {
        tokio::select! {
            () = cancelled => {}
            () = stop.cancelled() => {}
        }
    };
    events.query(envelope, options, move |request| async move {
        tokio::task::spawn_blocking(move || read_lookup(request.paths, request.query, cancelled))
            .await
            .map_err(|_| SchedulerError::Interrupted)?
            .map_err(LookupError)
    })
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct LookupError(String);

impl From<SchedulerError> for LookupError {
    fn from(error: SchedulerError) -> Self {
        Self(error.to_string())
    }
}

#[derive(Clone)]
struct LookupRequest {
    paths: Option<DataRoot>,
    query: Query,
}

impl EventPayload for LookupRequest {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Instance;
    const PHASE: LifecyclePhase = LifecyclePhase::Requested;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}
