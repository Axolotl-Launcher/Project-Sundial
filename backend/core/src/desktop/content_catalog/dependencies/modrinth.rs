// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeSet, HashMap};

use axlauncher_spi::modrinth::{
    CatalogError, ProjectKey, ProjectVersions, Version, VersionFilters, VersionId,
};

use super::super::modrinth::{project_summary, version_summary};
use super::super::modrinth_service::DesktopModrinth;
use super::{Prefetched, RequiredDependency, ResolvedDependency, SearchTarget, assemble};
use crate::desktop::content_catalog::Provider;

use super::{RequiredVersions, VersionSummary};
const RELEASE_WINDOW: u8 = 50;

pub(super) async fn resolve(
    mut dependencies: Vec<RequiredDependency>,
    target: &SearchTarget,
) -> Result<Vec<ResolvedDependency>, String> {
    let prefetched = prefetch(&mut dependencies)
        .await
        .map_err(|error| error.to_string())?;
    Ok(assemble(dependencies, prefetched, target, async |project| {
        required(project, target, async |query| {
            DesktopModrinth.list_versions(query).await
        })
        .await
        .map_err(|error| error.to_string())
    })
    .await)
}

async fn prefetch(dependencies: &mut [RequiredDependency]) -> Result<Prefetched, CatalogError> {
    let pins = dependencies
        .iter()
        .filter_map(|dependency| dependency.version_id.as_deref())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(VersionId::new)
        .collect::<Result<Vec<_>, _>>()?;
    let service = DesktopModrinth;
    let pinned = service
        .get_versions_batched(&pins)
        .await?
        .into_iter()
        .map(|version| (version.id.clone(), version_summary(version)))
        .collect::<HashMap<_, _>>();
    identify_projects(dependencies, &pinned);
    let keys = dependencies
        .iter()
        .filter_map(|dependency| dependency.project_id.as_deref())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(ProjectKey::new)
        .collect::<Result<Vec<_>, _>>()?;
    let projects = service.get_projects_batched(&keys).await?;
    Ok(Prefetched {
        projects: projects
            .into_iter()
            .map(|project| {
                (
                    project.id.clone(),
                    project_summary(project, Provider::Modrinth),
                )
            })
            .collect(),
        pinned,
    })
}

fn identify_projects(
    dependencies: &mut [RequiredDependency],
    pinned: &HashMap<String, crate::desktop::content_catalog::VersionSummary>,
) {
    for dependency in dependencies
        .iter_mut()
        .filter(|item| item.project_id.is_none())
    {
        if let Some(version) = dependency.version_id.as_ref().and_then(|id| pinned.get(id)) {
            dependency.project_id = Some(version.project_id.clone());
        }
    }
}

fn query(project: &str, target: &SearchTarget) -> Result<ProjectVersions, CatalogError> {
    Ok(ProjectVersions {
        project: ProjectKey::new(project)?,
        filters: VersionFilters {
            game_versions: vec![target.minecraft().to_owned()],
            loaders: target.loaders().to_vec(),
            limit: Some(RELEASE_WINDOW),
            ..VersionFilters::default()
        },
    })
}

pub(super) async fn releases(
    project: &str,
    target: &SearchTarget,
) -> Result<Vec<VersionSummary>, CatalogError> {
    Ok(DesktopModrinth
        .list_versions(query(project, target)?)
        .await?
        .into_iter()
        .filter(|version| version.project_id == project)
        .map(version_summary)
        .collect())
}

async fn required(
    project: &str,
    target: &SearchTarget,
    fetch: impl AsyncFn(ProjectVersions) -> Result<Vec<Version>, CatalogError>,
) -> Result<Option<VersionSummary>, CatalogError> {
    let mut query = query(project, target)?;
    let mut seen = BTreeSet::new();
    let mut versions = RequiredVersions::default();
    loop {
        let page = fetch(query.clone()).await?;
        let count = u8::try_from(page.len()).map_err(|_| CatalogError::InvalidResponse)?;
        let previous = seen.len();
        seen.extend(page.iter().map(|version| version.id.clone()));
        for version in page
            .into_iter()
            .filter(|version| version.project_id == project)
        {
            versions.consider(version_summary(version), target, Provider::Modrinth);
        }
        if count < RELEASE_WINDOW {
            return Ok(versions.best());
        }
        if count > RELEASE_WINDOW || previous == seen.len() {
            return Err(CatalogError::InvalidResponse);
        }
        query.filters.offset = Some(
            query
                .filters
                .offset
                .unwrap_or_default()
                .checked_add(u32::from(count))
                .ok_or(CatalogError::InvalidResponse)?,
        );
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/core/src/desktop/content_catalog/dependencies/modrinth.rs"]
mod tests;
