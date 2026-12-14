// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use super::super::super::curseforge::{
    CatalogError, DesktopCurseForge, FileDependency, FileFilters, ModLoaderType, PageRequest,
};
use super::super::curseforge::{client_versions, project_summary};
use super::{Prefetched, RequiredDependency, ResolvedDependency, SearchTarget, assemble};
use crate::desktop::content_catalog::{Provider, VersionSummary};

/// The CurseForge `RelationType` for a dependency the file cannot run without.
const REQUIRED_DEPENDENCY: u8 = 3;
/// The largest file page CurseForge serves, newest first.
const RELEASE_WINDOW: u8 = 50;

pub(in crate::desktop::content_catalog) fn required(
    dependencies: &[FileDependency],
) -> Vec<RequiredDependency> {
    dependencies
        .iter()
        .filter(|dependency| dependency.relation_type == REQUIRED_DEPENDENCY)
        .map(|dependency| RequiredDependency {
            provider: Provider::CurseForge,
            project_id: dependency.mod_id.to_string(),
            version_id: None,
        })
        .collect()
}

pub(super) async fn resolve(
    dependencies: Vec<RequiredDependency>,
    target: &SearchTarget,
) -> Result<Vec<ResolvedDependency>, String> {
    let ids = dependencies
        .iter()
        .map(|dependency| parse_id(&dependency.project_id))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let projects = DesktopCurseForge
        .get_mods(&ids)
        .await
        .map_err(|error| error.to_string())?;
    let prefetched = Prefetched {
        projects: projects
            .into_iter()
            .map(|project| (project.id.to_string(), project_summary(project)))
            .collect(),
        pinned: HashMap::new(),
    };
    Ok(assemble(dependencies, prefetched, target, async |project| {
        releases(project, target)
            .await
            .map_err(|error| error.to_string())
    })
    .await)
}

/// Lists the newest files for each accepted loader, since one CurseForge filter takes one loader.
async fn releases(
    project: &str,
    target: &SearchTarget,
) -> Result<Vec<VersionSummary>, CatalogError> {
    let project = parse_id(project)?;
    let loaders = target.curseforge_loaders();
    if loaders.is_empty() {
        return files(project, target, None).await;
    }
    let mut releases = Vec::new();
    for loader in loaders {
        releases.extend(files(project, target, Some(loader)).await?);
    }
    Ok(releases)
}

async fn files(
    project: u32,
    target: &SearchTarget,
    loader: Option<ModLoaderType>,
) -> Result<Vec<VersionSummary>, CatalogError> {
    let filters = FileFilters {
        game_version: Some(target.minecraft().to_owned()),
        loader,
        game_version_type_id: None,
    };
    let page = DesktopCurseForge
        .list_files_filtered(project, PageRequest::new(0, RELEASE_WINDOW)?, &filters)
        .await?;
    Ok(client_versions(page.into_items()))
}

fn parse_id(id: &str) -> Result<u32, CatalogError> {
    id.parse().map_err(|_| CatalogError::InvalidRequest)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/core/src/desktop/content_catalog/dependencies/curseforge.rs"]
mod tests;
