// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use axlauncher_spi::modrinth::{
    CatalogError, DependencyType, ProjectKey, ProjectVersions, VersionDependency, VersionFilters,
    VersionId,
};

use super::super::modrinth::{project_summary, version_summary};
use super::super::modrinth_service::DesktopModrinth;
use super::{Prefetched, RequiredDependency, ResolvedDependency, SearchTarget, assemble};
use crate::desktop::content_catalog::Provider;

/// Enough releases for one game version and loader to include a stable one behind prereleases.
const RELEASE_WINDOW: u8 = 50;

/// Required dependencies that name a project; version-only entries cannot be shown or resolved.
pub(in crate::desktop::content_catalog) fn required(
    dependencies: &[VersionDependency],
) -> Vec<RequiredDependency> {
    dependencies
        .iter()
        .filter(|dependency| matches!(dependency.dependency_type, DependencyType::Required))
        .filter_map(|dependency| {
            Some(RequiredDependency {
                provider: Provider::Modrinth,
                project_id: dependency.project_id.clone()?,
                version_id: dependency.version_id.clone(),
            })
        })
        .collect()
}

pub(super) async fn resolve(
    dependencies: Vec<RequiredDependency>,
    target: &SearchTarget,
) -> Result<Vec<ResolvedDependency>, String> {
    let prefetched = prefetch(&dependencies)
        .await
        .map_err(|error| error.to_string())?;
    Ok(assemble(dependencies, prefetched, target, async |project| {
        releases(project, target)
            .await
            .map_err(|error| error.to_string())
    })
    .await)
}

async fn prefetch(dependencies: &[RequiredDependency]) -> Result<Prefetched, CatalogError> {
    let keys = dependencies
        .iter()
        .map(|dependency| ProjectKey::new(dependency.project_id.as_str()))
        .collect::<Result<Vec<_>, _>>()?;
    let pins = dependencies
        .iter()
        .filter_map(|dependency| dependency.version_id.as_deref())
        .map(VersionId::new)
        .collect::<Result<Vec<_>, _>>()?;
    let service = DesktopModrinth;
    let (projects, pinned) = tokio::try_join!(service.get_projects_batched(&keys), async {
        if pins.is_empty() {
            return Ok(Vec::new());
        }
        service.get_versions_batched(&pins).await
    })?;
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
        pinned: pinned
            .into_iter()
            .map(|version| (version.id.clone(), version_summary(version)))
            .collect::<HashMap<_, _>>(),
    })
}

async fn releases(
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
