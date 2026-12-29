// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::desktop::modrinth::DesktopModrinth;
use axlauncher_spi::modrinth::{
    CatalogError, Project, ProjectGalleryImage, ProjectHit, ProjectKey, ProjectVersions,
    SearchResult, Version, VersionFilters,
};
use axlauncher_storage::DataDir;
use futures::{StreamExt, stream};
use url::Url;

use super::{
    Cursor, Description, DescriptionFormat, Lookup, PAGE_SIZE, Page, PageCursor, ProjectDetails,
    ProjectKind, ProjectSummary, Provider, Query, SearchTarget, VersionFile, VersionSummary,
    identity::PairMap, lookup_summary, model::SourceWindow,
};

/// Modrinth project page origin.
const PROJECT_ORIGIN: &str = "https://modrinth.com/";

const ALIAS_CHECK_CONCURRENCY: usize = 8;

mod contributors;
mod search;

pub(super) use search::{equals, filtered_search, search_request};

pub(super) async fn query(
    paths: Option<&DataDir>,
    pairs: &PairMap,
    query: Query,
) -> Result<Lookup, String> {
    paths.ok_or("Set a launcher data directory before querying Modrinth.")?;
    let service = DesktopModrinth;
    match query {
        Query::Search { .. } | Query::Dependencies(_) => {
            return Err("Expected a Modrinth project or file lookup.".into());
        }
        Query::Project { key, .. } => project(&service, pairs, key)
            .await
            .map(|item| Lookup::Project(Box::new(item))),
        Query::Versions {
            project_id, cursor, ..
        } => versions(&service, project_id, offset(cursor)?)
            .await
            .map(Lookup::Versions),
    }
    .map_err(|error| error.to_string())
}

fn offset(cursor: Option<PageCursor>) -> Result<u32, String> {
    match cursor.as_ref().map(PageCursor::provider_cursor) {
        None => Ok(0),
        Some(Some(Cursor::Modrinth(offset))) => Ok(offset),
        Some(_) => Err("The page belongs to a different catalog.".into()),
    }
}

pub(super) async fn search_window(
    term: String,
    search: &super::SearchRequest,
    offset: u32,
) -> Result<SourceWindow, CatalogError> {
    let request = filtered_search(term, search, offset)?;
    let SearchResult::Offset(page) = DesktopModrinth.search(request).await? else {
        return Err(CatalogError::InvalidResponse);
    };
    Ok(SourceWindow {
        total: page.total_hits,
        next: page.next_offset().map(Cursor::Modrinth),
        items: page
            .into_hits()
            .into_iter()
            .map(|hit| project_hit(hit, Provider::Modrinth))
            .collect(),
    })
}

pub(super) fn project_hit(hit: ProjectHit, source: Provider) -> ProjectSummary {
    let kinds = hit_project_types(&hit)
        .iter()
        .filter_map(|value| ProjectKind::from_modrinth(value))
        .collect();
    ProjectSummary {
        source,
        counterpart: None,
        id: hit.project_id,
        slug: Some(hit.slug),
        name: hit.title,
        summary: hit.description,
        icon_url: hit.icon_url,
        cover_url: hit
            .featured_gallery
            .filter(|url| !url.trim().is_empty())
            .or_else(|| hit.gallery.into_iter().next()),
        author: hit.author.filter(|author| !author.trim().is_empty()),
        name_zh: None,
        name_en: None,
        downloads: Some(hit.downloads),
        follows: hit.follows,
        updated: hit.date_modified,
        published: hit.date_created,
        loaders: hit
            .categories
            .into_iter()
            .filter(|tag| {
                matches!(
                    tag.as_str(),
                    "forge"
                        | "fabric"
                        | "quilt"
                        | "neoforge"
                        | "iris"
                        | "optifine"
                        | "canvas"
                        | "legacy-fabric"
                )
            })
            .collect(),
        categories: hit.display_categories,
        kinds,
    }
}

pub(super) async fn local_projects(
    ids: Vec<String>,
    search: &super::SearchRequest,
) -> Result<Vec<ProjectSummary>, CatalogError> {
    let target = search.target.as_ref();
    let filters = &search.filters;
    let keys = ids
        .into_iter()
        .map(ProjectKey::new)
        .collect::<Result<Vec<_>, _>>()?;
    let projects = DesktopModrinth.get_projects_batched(&keys).await?;
    let candidates = projects.into_iter().filter(|project| {
        search.kind.modrinth_type() == Some(project.project_type.as_str())
            && filters
                .version
                .as_ref()
                .is_none_or(|game| project.game_versions.contains(game))
            && filters
                .loader
                .is_none_or(|slug| project.loaders.iter().any(|loader| loader == slug))
            && (filters.tags.is_empty()
                || project
                    .categories
                    .iter()
                    .chain(&project.additional_categories)
                    .any(|tag| filters.tags.contains(&tag.as_str())))
            && target.is_none_or(|target| might_match_target(project, target))
    });
    let matched: Vec<_> = stream::iter(candidates)
        .map(|project| async move {
            let Some(target) = target else { return Some(project) };
            match has_matching_version(&DesktopModrinth, &project.id, target).await {
                Ok(true) => Some(project),
                Ok(false) => None,
                Err(error) => {
                    tracing::debug!(%error, project = %project.id, "could not verify local catalog match");
                    None
                }
            }
        })
        .buffered(ALIAS_CHECK_CONCURRENCY)
        .collect()
        .await;
    Ok(matched
        .into_iter()
        .flatten()
        .map(|project| project_summary(project, Provider::Modrinth))
        .collect())
}

fn might_match_target(project: &Project, target: &SearchTarget) -> bool {
    project
        .game_versions
        .iter()
        .any(|version| version == target.minecraft())
        && project
            .loaders
            .iter()
            .any(|loader| target.loaders().contains(loader))
}

async fn has_matching_version(
    service: &DesktopModrinth,
    id: &str,
    target: &SearchTarget,
) -> Result<bool, CatalogError> {
    let versions = service
        .list_versions(ProjectVersions {
            project: ProjectKey::new(id)?,
            filters: VersionFilters {
                game_versions: vec![target.minecraft().to_owned()],
                loaders: target.loaders().to_vec(),
                limit: Some(1),
                ..VersionFilters::default()
            },
        })
        .await?;
    Ok(versions
        .iter()
        .any(|version| version.project_id == id && version_matches_target(version, target)))
}

fn version_matches_target(version: &Version, target: &SearchTarget) -> bool {
    version
        .game_versions
        .iter()
        .any(|game| game == target.minecraft())
        && version
            .loaders
            .iter()
            .any(|loader| target.loaders().contains(loader))
}

pub(super) fn project_summary(project: Project, source: Provider) -> ProjectSummary {
    ProjectSummary {
        source,
        counterpart: None,
        id: project.id,
        slug: Some(project.slug),
        name: project.title,
        summary: project.description,
        icon_url: project.icon_url,
        cover_url: gallery_cover(&project.gallery),
        author: None,
        name_zh: None,
        name_en: None,
        downloads: Some(project.downloads),
        follows: project.followers,
        updated: project.updated,
        published: project.published,
        loaders: project.loaders,
        categories: project.categories,
        kinds: ProjectKind::from_modrinth(&project.project_type)
            .into_iter()
            .collect(),
    }
}

/// The featured gallery image, or the first one when none is featured.
pub(in crate::desktop) fn gallery_cover(gallery: &[ProjectGalleryImage]) -> Option<String> {
    gallery
        .iter()
        .find(|image| image.featured)
        .or_else(|| gallery.first())
        .map(|image| image.url.clone())
}

fn hit_project_types(hit: &ProjectHit) -> &[String] {
    if hit.all_project_types.is_empty() {
        return legacy_singular_project_type(hit);
    }
    &hit.all_project_types
}

#[axlauncher_attributes::compat(
    reason = "Fall back to Modrinth v2 singular project_type when all_project_types is empty",
    remove_when = "Desktop Modrinth search uses v3 project_types exclusively"
)]
fn legacy_singular_project_type(hit: &ProjectHit) -> &[String] {
    std::slice::from_ref(&hit.project_type)
}

async fn project(
    service: &DesktopModrinth,
    pairs: &PairMap,
    key: String,
) -> Result<ProjectDetails, CatalogError> {
    let project_key = ProjectKey::new(key)?;
    let metadata = project_metadata(service, pairs, project_key.clone());
    let ((project, profile, description, counterpart), versions) =
        tokio::try_join!(metadata, async {
            Ok::<_, CatalogError>(list_versions(service, project_key, 0).await)
        })?;
    Ok(ProjectDetails {
        preview_target: None,
        matching_release: Ok(None),
        profile,
        description: Ok(description),
        project,
        counterpart,
        versions: versions.map_err(|error| error.to_string()),
    })
}

async fn project_metadata(
    service: &DesktopModrinth,
    pairs: &PairMap,
    key: ProjectKey,
) -> Result<
    (
        ProjectSummary,
        super::ProjectProfile,
        Description,
        Option<ProjectSummary>,
    ),
    CatalogError,
> {
    let project = service.get_project(key).await?;
    let mut base = Url::parse(PROJECT_ORIGIN).expect("fixed project origin");
    base.path_segments_mut()
        .expect("HTTPS project path")
        .pop_if_empty()
        .push(&project.project_type)
        .push(&project.slug);
    let description = Description {
        source: project.body.clone(),
        format: DescriptionFormat::Markdown,
        base_url: Some(base),
    };
    let mut profile = super::ProjectProfile::modrinth(&project);
    let group = project.organization.clone();
    let mut project = project_summary(project, Provider::Modrinth);
    project.identify(pairs);
    let reference = project.source_ref();
    let (counterpart, authors) = tokio::join!(
        pairs.details(&reference, lookup_summary),
        contributors::load(service, &project.id, group.as_deref()),
    );
    profile.contributors = authors;
    Ok((project, profile, description, counterpart))
}

pub(super) async fn summary(id: &str) -> Result<ProjectSummary, CatalogError> {
    DesktopModrinth
        .get_project(ProjectKey::new(id)?)
        .await
        .map(|project| project_summary(project, Provider::Modrinth))
}

async fn versions(
    service: &DesktopModrinth,
    project: String,
    offset: u32,
) -> Result<Page<VersionSummary>, CatalogError> {
    list_versions(service, ProjectKey::new(project)?, offset).await
}

async fn list_versions(
    service: &DesktopModrinth,
    project: ProjectKey,
    offset: u32,
) -> Result<Page<VersionSummary>, CatalogError> {
    let items = service
        .list_versions(ProjectVersions {
            project,
            filters: VersionFilters {
                limit: Some(PAGE_SIZE + 1),
                offset: Some(offset),
                ..VersionFilters::default()
            },
        })
        .await?;
    let next_offset = (items.len() > usize::from(PAGE_SIZE))
        .then(|| offset.checked_add(u32::from(PAGE_SIZE)))
        .flatten();
    Ok(Page {
        items: items
            .into_iter()
            .take(usize::from(PAGE_SIZE))
            .map(version_summary)
            .collect(),
        next: next_offset.map(|offset| PageCursor::new(Cursor::Modrinth(offset))),
    })
}

pub(super) fn version_summary(version: Version) -> VersionSummary {
    let relations = super::model::Relations::modrinth(&version.dependencies);
    VersionSummary {
        relations: relations.all,
        id: version.id,
        project_id: version.project_id,
        number: version.version_number,
        date: Some(version.date_published),
        channel: Some(version.version_type.into()),
        game_versions: version.game_versions,
        loaders: version.loaders,
        files: version
            .files
            .into_iter()
            .map(VersionFile::modrinth)
            .collect(),
        external_downloads: Vec::new(),
        dependencies: relations.required,
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/content_catalog/modrinth.rs"]
mod tests;
