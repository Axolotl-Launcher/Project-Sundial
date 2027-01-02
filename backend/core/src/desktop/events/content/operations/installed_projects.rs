// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{collections::BTreeSet, sync::Arc};

use crate::desktop::modrinth::DesktopModrinth;
use axlauncher_content_index::{ContentIndex, Freshen, IndexError, Sha1};
use axlauncher_instance_content::file_reads::{ArchivedFile, LocalHash, read_archives};
use axlauncher_state::profile::{
    ContentBasis, ContentDestination, content_basis, scan_destination,
};
use axlauncher_storage::DataDir;
use futures::FutureExt;

use crate::desktop::{content_catalog::equivalences::project_pairs, curseforge::DesktopCurseForge};

use super::super::round::scan_file;
use super::super::{
    ContentError, ContentInstance, DesktopContent, Platform, ProjectRef,
    adapters::{ModrinthPort, identify_archives, on_remote},
};

pub(super) async fn scan_installed(
    instance: &ContentInstance,
    destination: &ContentDestination,
    enabled_only: bool,
) -> Result<Vec<ArchivedFile>, ContentError> {
    let directory = instance.game_directory();
    let cache = instance.read_cache()?;
    let files = scan_destination(directory, destination).map_err(plan_error)?;
    let files = files
        .into_iter()
        .filter_map(scan_file)
        .filter(|(_, _, enabled)| !enabled_only || *enabled);
    read_archives(directory, &cache, files)
        .await
        .map_err(plan_error)
}

pub(super) fn plan_error(error: impl std::fmt::Display) -> ContentError {
    ContentError::Plan(error.to_string())
}

fn providers(curseforge: bool) -> impl Iterator<Item = Platform> {
    std::iter::once(Platform::Modrinth).chain(curseforge.then_some(Platform::CurseForge))
}

pub struct InstalledProjects {
    projects: BTreeSet<ProjectRef>,
    unchecked: BTreeSet<Platform>,
    basis: ContentBasis,
}

impl InstalledProjects {
    pub fn contains(&self, project: &ProjectRef) -> bool {
        self.projects.contains(project)
    }

    pub fn has_unchecked_files(&self, platform: Platform) -> bool {
        self.unchecked.contains(&platform)
    }

    pub fn is_addable(&self, project: &ProjectRef) -> bool {
        !self.contains(project)
            && project
                .platform()
                .is_some_and(|platform| !self.has_unchecked_files(platform))
    }

    fn matches(&self, basis: &ContentBasis) -> bool {
        &self.basis == basis
    }
}

impl DesktopContent {
    // no-trace: inspection work under the enclosing content operation span
    pub async fn installed_projects(
        &self,
        instance: &ContentInstance,
        destination: ContentDestination,
        previous: Option<Arc<InstalledProjects>>,
    ) -> Result<Option<InstalledProjects>, ContentError> {
        if !instance.belongs_to(&self.data) {
            return Err(ContentError::InstanceChanged);
        }
        let tasks = Arc::clone(&self.tasks);
        let data = self.data.clone();
        let instance = instance.clone();
        let inspection = on_remote(move || async move {
            let work = inspect_if_changed(&tasks, data, instance, destination, previous.as_deref());
            std::panic::AssertUnwindSafe(work)
                .catch_unwind()
                .await
                .map_err(inspection_panic)?
        });
        super::super::runtime()
            .ok_or(ContentError::Runtime)?
            .spawn(inspection)
            .await
            .map_err(inspection_error)?
    }
}

fn inspection_panic(panic: Box<dyn std::any::Any + Send>) -> ContentError {
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("inspection thread panicked");
    inspection_error(message)
}

fn inspection_error(error: impl std::fmt::Display) -> ContentError {
    tracing::warn!(%error, "installed project inspection failed");
    ContentError::Inspection(error.to_string())
}

async fn inspect_if_changed(
    tasks: &super::super::ContentTasks,
    data: DataDir,
    instance: ContentInstance,
    destination: ContentDestination,
    previous: Option<&InstalledProjects>,
) -> Result<Option<InstalledProjects>, ContentError> {
    instance.target()?;
    let directory = instance.game_directory();
    if let Some(previous) = previous {
        let basis = content_basis(directory, &destination).map_err(plan_error)?;
        if previous.matches(&basis) {
            return Ok(None);
        }
    }
    let _foreground = tasks.hold_inspection(directory)?;
    inspect(data, instance, destination).await.map(Some)
}

async fn inspect(
    data: DataDir,
    instance: ContentInstance,
    destination: ContentDestination,
) -> Result<InstalledProjects, ContentError> {
    let directory = instance.game_directory();
    let basis = content_basis(directory, &destination).map_err(plan_error)?;
    let archives = scan_installed(&instance, &destination, true).await?;
    let hashes: Vec<_> = archives.iter().map(|file| file.sha1().clone()).collect();
    let index = ContentIndex::new(&data);
    let curseforge = DesktopCurseForge.is_configured();
    let needed = lookups_needed(&index, &hashes, curseforge).map_err(plan_error)?;
    if !needed.is_empty() {
        let locals = archives
            .iter()
            .filter(|file| needed.contains(file.sha1()))
            .map(|file| file.local_hash(directory))
            .collect();
        identify(&data, locals).await;
    }
    let snapshot = installed_snapshot(&index, &hashes, curseforge, basis).map_err(plan_error)?;
    if !snapshot.matches(&content_basis(directory, &destination).map_err(plan_error)?) {
        return Err(plan_error(
            "the content directory changed during the installation check",
        ));
    }
    instance.target()?;
    Ok(snapshot)
}

fn lookups_needed(
    index: &ContentIndex,
    hashes: &[Sha1],
    curseforge: bool,
) -> Result<BTreeSet<Sha1>, IndexError> {
    let index = index.session()?;
    let mut needed = BTreeSet::new();
    for platform in providers(curseforge) {
        needed.extend(index.lookup_needs(hashes, platform, Freshen::Expired)?);
    }
    Ok(needed)
}

async fn identify(data: &DataDir, hashes: Vec<LocalHash>) {
    let modern = Some(ModrinthPort(&DesktopModrinth));
    if let Err(error) = identify_archives(data, modern.as_ref(), hashes, []).await {
        tracing::debug!(%error, "could not identify all installed archives for Discover");
    }
}

fn installed_snapshot(
    index: &ContentIndex,
    hashes: &[Sha1],
    curseforge: bool,
    basis: ContentBasis,
) -> Result<InstalledProjects, IndexError> {
    let index = index.session()?;
    let mut projects: BTreeSet<_> = index
        .describe(hashes, None)?
        .into_iter()
        .flat_map(|entry| entry.identities)
        .collect();
    for (left, right) in project_pairs() {
        if projects.contains(&left) {
            projects.insert(right);
        } else if projects.contains(&right) {
            projects.insert(left);
        }
    }
    let mut unchecked = BTreeSet::new();
    for platform in providers(curseforge) {
        if !index
            .lookup_needs(hashes, platform, Freshen::Expired)?
            .is_empty()
        {
            unchecked.insert(platform);
        }
    }
    Ok(InstalledProjects {
        projects,
        unchecked,
        basis,
    })
}

#[cfg(test)]
#[path = "../../../../../../../tests/backend/core/src/desktop/events/content/operations/installed_projects.rs"]
mod tests;
