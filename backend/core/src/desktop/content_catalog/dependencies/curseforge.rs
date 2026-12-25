// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use super::super::super::curseforge::{
    CatalogError, DesktopCurseForge, FileFilters, ModLoaderType, PageRequest,
};
use super::super::curseforge::{client_versions, project_summary};
use super::{Prefetched, RequiredDependency, ResolvedDependency, SearchTarget, assemble};
use crate::desktop::content_catalog::VersionSummary;

/// The largest file page CurseForge serves, newest first.
const RELEASE_WINDOW: u8 = 50;

pub(super) async fn resolve(
    dependencies: Vec<RequiredDependency>,
    target: &SearchTarget,
) -> Result<Vec<ResolvedDependency>, String> {
    let ids = dependencies
        .iter()
        .map(|dependency| parse_id(dependency.project_id.as_deref().unwrap_or_default()))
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
        list(project, target, true)
            .await
            .map_err(|error| error.to_string())
    })
    .await)
}

/// Lists the newest files for each accepted loader, since one CurseForge filter takes one loader.
pub(super) async fn releases(
    project: &str,
    target: &SearchTarget,
) -> Result<Vec<VersionSummary>, CatalogError> {
    list(project, target, false).await
}

async fn list(
    project: &str,
    target: &SearchTarget,
    required: bool,
) -> Result<Vec<VersionSummary>, CatalogError> {
    let project = parse_id(project)?;
    let loaders = target.curseforge_loaders();
    if loaders.is_empty() {
        return files(project, target, None).await;
    }
    let mut releases = Vec::new();
    for loader in loaders {
        let mut page = files(project, target, Some(loader)).await?;
        if required {
            let name = axlauncher_instance_content::targets::loader_name(loader);
            for version in &mut page {
                if version.loaders.is_empty() {
                    version.loaders.push(name.into());
                }
            }
        }
        releases.extend(page);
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
