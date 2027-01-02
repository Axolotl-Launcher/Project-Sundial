// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::future::Future;
use std::num::NonZeroU16;
use std::time::Duration;

use axlauncher_event::{
    CallbackOptions, EventCategory, EventEnvelope, EventOrigin, EventPayload, EventScope,
    LifecyclePhase,
};
use axlauncher_install::vanilla;
use axlauncher_mc_version::{JavaVersionKind, classify_java};
use axlauncher_observability::{Metrics, TraceContext, metric, operation_span};
use axlauncher_scheduler_backend::{Reply, SchedulerError};
use axlauncher_spi::{LoaderError, ModLoader};
use tracing::Instrument;
use uuid::Uuid;

use crate::desktop::composition::DesktopDrivers;
use crate::desktop::events::DesktopEvents;
use crate::desktop::settings::DownloadOptions;

pub use crate::desktop::loader_support::supported_kinds as supported_loaders;
pub use axlauncher_spi::LoaderKind;

const CATALOG_QUERY_TIMEOUT: std::time::Duration = Duration::from_secs(20);

const CATALOG_TIMEOUT: Duration = Duration::from_secs(15);
const CATALOG_QUERY: CallbackOptions =
    CallbackOptions::new("version-catalog", 0, CATALOG_QUERY_TIMEOUT);

pub struct MinecraftCatalog {
    latest: String,
    entries: Vec<(String, MinecraftVersionKind)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinecraftVersionKind {
    Release,
    Snapshot,
    PreRelease,
    ReleaseCandidate,
    AprilFools,
    Ancient,
    Other,
}

impl MinecraftCatalog {
    pub fn new(latest: String, entries: impl IntoIterator<Item = (String, String)>) -> Self {
        let entries = entries
            .into_iter()
            .map(|(id, manifest_kind)| {
                let kind = display_kind(&id, &manifest_kind);
                (id, kind)
            })
            .collect();
        Self { latest, entries }
    }

    pub fn latest_release(&self) -> &str {
        &self.latest
    }

    pub fn entries(&self) -> impl Iterator<Item = (&str, MinecraftVersionKind)> {
        self.entries.iter().map(|(id, kind)| (id.as_str(), *kind))
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn display_kind(id: &str, manifest_kind: &str) -> MinecraftVersionKind {
    if axlauncher_mc_version::april_fools(id) {
        return MinecraftVersionKind::AprilFools;
    }
    match classify_java(id, Some(manifest_kind)).map(|version| version.kind()) {
        Some(JavaVersionKind::Release) => MinecraftVersionKind::Release,
        Some(JavaVersionKind::Snapshot) => MinecraftVersionKind::Snapshot,
        Some(JavaVersionKind::PreRelease) => MinecraftVersionKind::PreRelease,
        Some(JavaVersionKind::ReleaseCandidate) => MinecraftVersionKind::ReleaseCandidate,
        Some(JavaVersionKind::OldBeta | JavaVersionKind::OldAlpha) => MinecraftVersionKind::Ancient,
        None => MinecraftVersionKind::Other,
    }
}

#[derive(Clone)]
pub struct LoaderBuild {
    version: String,
    stable: bool,
}

impl LoaderBuild {
    pub fn new(version: String, stable: bool) -> Self {
        Self { version, stable }
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn is_stable(&self) -> bool {
        self.stable
    }
}

#[derive(Clone)]
struct CatalogQuery<T>(T);

impl<T: Send + Sync + 'static> EventPayload for CatalogQuery<T> {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Instance;
    const PHASE: LifecyclePhase = LifecyclePhase::Requested;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct CatalogQueryError(String);

impl From<SchedulerError> for CatalogQueryError {
    fn from(value: SchedulerError) -> Self {
        Self(value.to_string())
    }
}

// no-trace: submits a traced desktop event query; the event pipeline owns the operation span.
pub fn minecraft_versions(
    events: &DesktopEvents,
    options: DownloadOptions,
) -> Reply<MinecraftCatalog, CatalogQueryError> {
    let query = catalog_envelope(CatalogQuery(options));
    let drivers = events.session_drivers();
    events.query(query, CATALOG_QUERY, move |query| {
        blocking_catalog(move || read_minecraft_versions(query.0, drivers))
    })
}

async fn read_minecraft_versions(
    options: DownloadOptions,
    drivers: DesktopDrivers,
) -> Result<MinecraftCatalog, String> {
    let network = options.network(&drivers)?;
    let catalog = vanilla::versions(&network).await?;
    Ok(MinecraftCatalog::new(
        catalog.latest_release().to_owned(),
        catalog
            .entries()
            .map(|(id, kind)| (id.to_owned(), kind.to_owned())),
    ))
}

// no-trace: submits a traced desktop event query; the event pipeline owns the operation span.
pub fn loader_versions(
    events: &DesktopEvents,
    options: DownloadOptions,
    kind: LoaderKind,
    game_version: String,
) -> Reply<Vec<LoaderBuild>, CatalogQueryError> {
    let query = catalog_envelope(CatalogQuery((options, kind, game_version)));
    let drivers = events.session_drivers();
    events.query(query, CATALOG_QUERY, move |query| {
        blocking_catalog(move || read_loader_builds(query.0, drivers))
    })
}

async fn read_loader_builds(
    (options, kind, game_version): (DownloadOptions, LoaderKind, String),
    drivers: DesktopDrivers,
) -> Result<Vec<LoaderBuild>, String> {
    crate::desktop::loader_support::supports(kind).map_err(|error| error.to_string())?;
    let provider = axlauncher_loader::provider(options.network(&drivers)?, kind)
        .map_err(|error| error.to_string())?;
    match provider.versions(&game_version).await {
        Ok(versions) => Ok(versions
            .into_iter()
            .map(|version| LoaderBuild::new(version.version, version.stable == Some(true)))
            .collect()),
        Err(LoaderError::NoVersions { .. }) => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

// no-trace: submits a traced desktop event query for an additional loader's releases.
pub fn adjunct_versions(
    events: &DesktopEvents,
    options: DownloadOptions,
    kind: LoaderKind,
    game_version: String,
) -> Reply<Vec<LoaderBuild>, CatalogQueryError> {
    let query = catalog_envelope(CatalogQuery((options, kind, game_version)));
    let drivers = events.session_drivers();
    events.query(query, CATALOG_QUERY, move |query| {
        blocking_catalog(move || read_adjunct_builds(query.0, drivers))
    })
}

async fn read_adjunct_builds(
    (options, kind, game_version): (DownloadOptions, LoaderKind, String),
    drivers: DesktopDrivers,
) -> Result<Vec<LoaderBuild>, String> {
    if !crate::desktop::loader_support::is_adjunct(kind) {
        return Err(format!("{kind} is not an additional loader."));
    }
    if options.mirrors().files == axlauncher_network::MirrorPreference::OfficialOnly {
        return Err(format!(
            "{kind} downloads use a download mirror. Allow mirrors in the download source settings to continue."
        ));
    }
    match kind {
        LoaderKind::OptiFine => {
            let network = options.network(&drivers)?;
            match axlauncher_loader::optifine::releases(&network, &game_version).await {
                Ok(releases) => Ok(releases
                    .into_iter()
                    .map(|release| LoaderBuild::new(release.version, release.stable))
                    .collect()),
                Err(LoaderError::NoVersions { .. }) => Ok(Vec::new()),
                Err(error) => Err(error.to_string()),
            }
        }
        other => Err(format!("{other} is not an additional loader.")),
    }
}

// no-trace: submits a traced desktop event query for the OptiFabric companion mod.
pub fn optifabric_file(
    events: &DesktopEvents,
    game_version: String,
) -> Reply<Option<String>, CatalogQueryError> {
    let query = catalog_envelope(CatalogQuery(game_version));
    events.query(query, CATALOG_QUERY, move |query| {
        blocking_catalog(move || read_optifabric_file(query.0))
    })
}

async fn read_optifabric_file(game_version: String) -> Result<Option<String>, String> {
    crate::desktop::installation::optifabric::resolve(&game_version)
        .await
        .map(|file| file.map(|file| file.file_name))
}

fn catalog_envelope<T: Send + Sync + 'static>(
    query: CatalogQuery<T>,
) -> EventEnvelope<CatalogQuery<T>> {
    EventEnvelope::new(
        EventScope::Installation(Uuid::new_v4()),
        EventOrigin::User,
        query,
    )
}

async fn blocking_catalog<T: Send + 'static, F: Future<Output = Result<T, String>>>(
    read: impl FnOnce() -> F + Send + 'static,
) -> Result<T, CatalogQueryError> {
    let (mut reply, waiting) = tokio::sync::oneshot::channel::<()>();
    let work = tokio::task::spawn_blocking(move || {
        super::super::on_current_runtime(async {
            tokio::select! {
                biased;
                () = reply.closed() => Err("The catalog request was cancelled.".to_owned()),
                result = catalog_request(async { read().await }) => result,
            }
        })
        .map_err(|error| error.to_string())?
    });
    let result = work
        .await
        .map_err(|error| CatalogQueryError(error.to_string()))?
        .map_err(CatalogQueryError);
    drop(waiting);
    result
}

async fn catalog_request<T>(request: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    let started = std::time::Instant::now();
    let span = operation_span("catalog.request", TraceContext::root());
    let metrics = Metrics::global();
    metrics.counter(metric::NETWORK_REQUESTS).inc();
    let result = tokio::time::timeout(CATALOG_TIMEOUT, request)
        .instrument(span)
        .await
        .unwrap_or_else(|_| Err("The request timed out.".to_owned()));
    metrics
        .histogram(metric::NETWORK_DURATION)
        .observe(started.elapsed());
    if result.is_err() {
        metrics.counter(metric::NETWORK_FAILURES).inc();
    }
    result
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/catalog.rs"]
mod tests;
