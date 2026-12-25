// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use super::super::super::curseforge::{
    CatalogError, DesktopCurseForge, File, FileFilters, ModLoaderType, Page, PageRequest,
};
use super::super::curseforge::{client_versions, project_summary};
use super::{
    Prefetched, Provider, RequiredDependency, RequiredVersions, ResolvedDependency, SearchTarget,
    assemble,
};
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
        required(project, target, async |id, page, filters| {
            DesktopCurseForge
                .list_files_filtered(id, page, filters)
                .await
        })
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

async fn required(
    project: &str,
    target: &SearchTarget,
    fetch: impl AsyncFn(u32, PageRequest, &FileFilters) -> Result<Page<File>, CatalogError>,
) -> Result<Option<VersionSummary>, CatalogError> {
    let id = parse_id(project)?;
    let mut versions = RequiredVersions::default();
    let loaders = target.curseforge_loaders();
    let filters = loaders
        .iter()
        .copied()
        .map(Some)
        .chain(loaders.is_empty().then_some(None));
    let mut evidence = HashMap::<String, Vec<String>>::new();
    for loader in filters {
        let filters = file_filters(target, loader);
        let mut next = Some(PageRequest::new(0, RELEASE_WINDOW)?);
        while let Some(request) = next {
            let page = fetch(id, request, &filters).await?;
            let (files, continuation) = checked_page(page, request)?;
            next = continuation;
            consider_page(&mut versions, &mut evidence, files, project, target, loader);
        }
    }
    Ok(versions.best())
}

fn consider_page(
    versions: &mut RequiredVersions,
    evidence: &mut HashMap<String, Vec<String>>,
    files: Vec<File>,
    project: &str,
    target: &SearchTarget,
    loader: Option<ModLoaderType>,
) {
    let queried = loader.map(axlauncher_instance_content::targets::loader_name);
    for mut version in client_versions(files) {
        if version.project_id != project {
            continue;
        }
        let tags = evidence.entry(version.id.clone()).or_default();
        tags.append(&mut version.loaders);
        tags.extend(queried.map(str::to_owned));
        tags.sort_unstable();
        tags.dedup();
        version.loaders.clone_from(tags);
        versions.consider(version, target, Provider::CurseForge);
    }
}

fn checked_page(
    page: Page<File>,
    request: PageRequest,
) -> Result<(Vec<File>, Option<PageRequest>), CatalogError> {
    let page = page.validate(request)?;
    let next = page.next_request();
    let total = page.total_count();
    let files = page.into_items();
    let count = u32::try_from(files.len()).map_err(|_| CatalogError::InvalidResponse)?;
    if next.is_none() && request.index() + count < total {
        return Err(CatalogError::InvalidResponse);
    }
    Ok((files, next))
}

fn file_filters(target: &SearchTarget, loader: Option<ModLoaderType>) -> FileFilters {
    FileFilters {
        game_version: Some(target.minecraft().to_owned()),
        loader,
        game_version_type_id: None,
    }
}

async fn files(
    project: u32,
    target: &SearchTarget,
    loader: Option<ModLoaderType>,
) -> Result<Vec<VersionSummary>, CatalogError> {
    let filters = file_filters(target, loader);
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
