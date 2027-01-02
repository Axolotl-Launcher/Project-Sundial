// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU16,
    sync::Arc,
    time::Duration,
};

use crate::desktop::modrinth::DesktopModrinth;
use axlauncher_content_index::{ContentIndex, InstalledMatch, Sha1, Target};
use axlauncher_event::{
    CallbackOptions, EventCategory, EventEnvelope, EventOrigin, EventPayload, EventScope,
    LifecyclePhase,
};
use axlauncher_instance_content::{
    file_reads::{ArchivedFile, LocalHash},
    plan::{self, InstalledFile, InstalledSet, PlanRequest, PlannedInstall},
};
use axlauncher_scheduler_backend::SchedulerError;
use axlauncher_state::profile::{ContentBasis, ContentDestination, content_basis};
use axlauncher_storage::DataDir;
use uuid::Uuid;

use crate::desktop::curseforge::DesktopCurseForge;

use super::super::{
    ContentError, ContentInstance, DesktopContent, Platform, ProjectRef,
    adapters::{ModrinthPort, identify_archives, on_remote},
};
use super::installed_projects::{plan_error, scan_installed};

pub use axlauncher_instance_content::plan::{
    PlanNote, PlanNoteKind, Suggestion, Unresolved, UnresolvedReason,
};

const PLAN_QUERY_TIMEOUT: std::time::Duration = Duration::from_secs(120);

const PLAN_QUERY: CallbackOptions = CallbackOptions::new("content-plan", 0, PLAN_QUERY_TIMEOUT);

#[derive(Clone)]
pub struct ContentPlan(Arc<Plan>);

#[path = "project_details.rs"]
mod project_details;

struct ProjectDetails {
    name: String,
    icon: Option<String>,
}

struct Plan {
    instance: ContentInstance,
    destination: ContentDestination,
    target: Target,
    resolved: plan::PlanParts<ContentBasis>,
    projects: BTreeMap<ProjectRef, ProjectDetails>,
}

#[cfg(test)]
#[path = "../../../../../../../tests/backend/core/src/desktop/events/content/operations/plan.rs"]
mod tests;

#[cfg(test)]
pub(super) use tests::{fixture as plan_fixture, fixture_for as plan_fixture_for};

impl ContentPlan {
    pub(super) fn placement(
        &self,
    ) -> (
        &ContentInstance,
        &ContentDestination,
        &Target,
        &ContentBasis,
    ) {
        (
            &self.0.instance,
            &self.0.destination,
            &self.0.target,
            &self.0.resolved.basis,
        )
    }
    pub(super) fn downloads(&self) -> &[PlannedInstall] {
        &self.0.resolved.install
    }
    pub fn unresolved(&self) -> &[Unresolved] {
        &self.0.resolved.unresolved
    }
    pub fn optional(&self) -> &[Suggestion] {
        &self.0.resolved.optional
    }
    pub fn sources(&self) -> &plan::DependencySources {
        &self.0.resolved.sources
    }
    pub fn notes(&self) -> &[PlanNote] {
        &self.0.resolved.notes
    }
    // no-trace: pure projection over planned byte counts
    pub fn total_bytes(&self) -> u64 {
        self.0.resolved.total_bytes
    }
}

#[derive(Clone)]
struct Review {
    instance: ContentInstance,
    destination: ContentDestination,
    roots: Vec<ProjectRef>,
    accepted: Vec<ProjectRef>,
}

impl Review {
    fn target(&self) -> Result<Target, ContentError> {
        self.instance
            .target_for(self.destination.kind())?
            .ok_or_else(|| {
                ContentError::Plan("the instance has no compatible content target".into())
            })
    }
    fn providers(&self) -> BTreeSet<Platform> {
        self.roots
            .iter()
            .chain(&self.accepted)
            .filter_map(ProjectRef::platform)
            .collect::<BTreeSet<_>>()
    }
}
impl EventPayload for Review {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::OBSERVE_ONLY;
    const CATEGORY: EventCategory = EventCategory::Instance;
    const PHASE: LifecyclePhase = LifecyclePhase::Requested;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

impl From<SchedulerError> for ContentError {
    fn from(error: SchedulerError) -> Self {
        Self::Plan(error.to_string())
    }
}

impl DesktopContent {
    // no-trace: the content-plan event query owns the inspection span and completion outcome.
    pub async fn plan(
        &self,
        instance: &ContentInstance,
        destination: ContentDestination,
        roots: Vec<ProjectRef>,
        accepted: Vec<ProjectRef>,
    ) -> Result<ContentPlan, ContentError> {
        if !instance.belongs_to(&self.data) {
            return Err(ContentError::InstanceChanged);
        }
        let _foreground = self.tasks.hold_inspection(instance.game_directory())?;
        let request = Review {
            instance: instance.clone(),
            destination,
            roots,
            accepted,
        };
        self.query_plan(request).await
    }

    async fn query_plan(&self, request: Review) -> Result<ContentPlan, ContentError> {
        let data = self.data.clone();
        let event = EventEnvelope::new(
            EventScope::Installation(Uuid::new_v4()),
            EventOrigin::User,
            request,
        );
        let (keep_alive, cancelled) = futures::channel::oneshot::channel::<()>();
        let result = self
            .plan_events
            .query(event, PLAN_QUERY, move |request| async move {
                tokio::select! {
                    biased;
                    _ = cancelled => Err(SchedulerError::Cancelled.into()),
                    result = on_remote(move || review(data, request)) => result,
                }
            })
            .await;
        drop(keep_alive);
        result
    }
}

async fn review(data: DataDir, request: Review) -> Result<ContentPlan, ContentError> {
    let target = request.target()?;
    let client = Some(&DesktopModrinth);
    let modern = client.map(ModrinthPort);
    let providers = request.providers();
    let (basis, installed, equivalences) =
        inventory(&data, &request.instance, &request.destination, |hashes| {
            identify_archives(&data, modern.as_ref(), hashes, providers)
        })
        .await?;
    let resolved = plan::plan(
        modern.as_ref(),
        &DesktopCurseForge,
        PlanRequest {
            roots: request.roots,
            accepted_optionals: request.accepted,
            target: target.clone(),
            basis,
            installed,
            equivalences,
        },
    )
    .await
    .map_err(plan_error)?;
    let resolved = resolved.into_parts();
    let projects = project_details::load(client, &resolved).await;
    Ok(ContentPlan(Arc::new(Plan {
        instance: request.instance,
        destination: request.destination,
        target,
        resolved,
        projects,
    })))
}

async fn inventory<F: Future<Output = Result<(), ContentError>>>(
    data: &DataDir,
    instance: &ContentInstance,
    destination: &ContentDestination,
    identify: impl FnOnce(Vec<LocalHash>) -> F,
) -> Result<(ContentBasis, InstalledSet, Vec<(ProjectRef, ProjectRef)>), ContentError> {
    let directory = instance.game_directory();
    let basis = content_basis(directory, destination).map_err(plan_error)?;
    let inventory = scan_installed(instance, destination, false).await?;
    let hashes: Vec<_> = inventory.iter().map(|file| file.sha1().clone()).collect();
    let index = ContentIndex::new(data);
    let mut matches = installed_matches(&index, &hashes)?;
    let unidentified = unmatched_hashes(directory, &inventory, &matches);
    if !unidentified.is_empty() {
        identify(unidentified).await?;
        matches = installed_matches(&index, &hashes)?;
    }
    if content_basis(directory, destination).map_err(plan_error)? != basis {
        return Err(plan_error("the content directory changed during review"));
    }
    let installed = installed_set(inventory, matches);
    let pairs = crate::desktop::content_catalog::equivalences::project_pairs();
    Ok((basis, installed, pairs))
}

fn unmatched_hashes(
    directory: &std::path::Path,
    inventory: &[ArchivedFile],
    matches: &[Option<InstalledMatch>],
) -> Vec<LocalHash> {
    inventory
        .iter()
        .zip(matches)
        .filter(|(_, matched)| matched.is_none())
        .map(|(file, _)| file.local_hash(directory))
        .collect()
}

fn installed_set(
    inventory: Vec<ArchivedFile>,
    matches: Vec<Option<InstalledMatch>>,
) -> InstalledSet {
    let installed = inventory
        .into_iter()
        .zip(matches)
        .filter_map(|(file, matched)| Some(installed_file(file, matched?)))
        .collect();
    InstalledSet(installed)
}

fn installed_file(file: ArchivedFile, matched: InstalledMatch) -> InstalledFile {
    let (path, stamp, sha1, enabled) = file.into_parts();
    InstalledFile {
        path,
        stamp,
        sha1,
        enabled,
        project: matched.project,
        version: Some(matched.reference),
    }
}

fn installed_matches(
    index: &ContentIndex,
    hashes: &[Sha1],
) -> Result<Vec<Option<InstalledMatch>>, ContentError> {
    index
        .session()
        .and_then(|session| session.installed_matches(hashes))
        .map_err(plan_error)
}
