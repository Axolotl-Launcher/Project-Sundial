// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeSet, HashMap};

use axlauncher_spi::modrinth::{
    CatalogError, ProjectKey, ProjectVersions, VersionFilters, VersionId,
};

use super::super::modrinth::{project_summary, version_summary};
use super::super::modrinth_service::DesktopModrinth;
use super::{Prefetched, RequiredDependency, ResolvedDependency, SearchTarget, assemble};
use crate::desktop::content_catalog::Provider;

/// Enough releases for one game version and loader to include a stable one behind prereleases.
const RELEASE_WINDOW: u8 = 50;

pub(super) async fn resolve(
    mut dependencies: Vec<RequiredDependency>,
    target: &SearchTarget,
) -> Result<Vec<ResolvedDependency>, String> {
    let prefetched = prefetch(&mut dependencies)
        .await
        .map_err(|error| error.to_string())?;
    Ok(assemble(dependencies, prefetched, target, async |project| {
        releases(project, target)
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

pub(super) async fn releases(
    project: &str,
    target: &SearchTarget,
) -> Result<Vec<crate::desktop::content_catalog::VersionSummary>, CatalogError> {
    let versions = DesktopModrinth
        .list_versions(ProjectVersions {
            project: ProjectKey::new(project)?,
            filters: VersionFilters {
                game_versions: vec![target.minecraft().to_owned()],
                loaders: target.loaders().to_vec(),
                limit: Some(RELEASE_WINDOW),
                ..VersionFilters::default()
            },
        })
        .await?;
    Ok(versions
        .into_iter()
        .filter(|version| version.project_id == project)
        .map(version_summary)
        .collect())
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/core/src/desktop/content_catalog/dependencies/modrinth.rs"]
mod tests;
