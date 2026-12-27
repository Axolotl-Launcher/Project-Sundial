// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_spi::curseforge::{FileReleaseType, ModLoaderType};
use url::Url;

use super::super::curseforge::{
    CatalogError, DesktopCurseForge, File, Mod, PageRequest, Search, SearchSort as CurseForgeSort,
    SortOrder,
};
use super::{
    Cursor, Description, DescriptionFormat, Lookup, PAGE_SIZE, Page, PageCursor, ProjectDetails,
    ProjectKind, ProjectSummary, Provider, Query, ReleaseChannel, SearchOrder, VersionFile,
    VersionSummary, identity::PairMap, lookup_summary, model::SourceWindow,
};

pub(super) async fn query(pairs: &PairMap, query: Query) -> Result<Lookup, String> {
    match query {
        Query::Search { .. } | Query::Dependencies(_) => {
            return Err("Expected a CurseForge project or file lookup.".into());
        }
        Query::Project { key, kind, .. } => project(pairs, &key, kind)
            .await
            .map(|item| Lookup::Project(Box::new(item))),
        Query::Versions {
            project_id, cursor, ..
        } => versions(parse_id(&project_id)?, page_request(cursor)?)
            .await
            .map(Lookup::Versions),
    }
    .map_err(|error| error.to_string())
}

fn page_request(cursor: Option<PageCursor>) -> Result<PageRequest, String> {
    match cursor.as_ref().map(PageCursor::provider_cursor) {
        None => PageRequest::new(0, PAGE_SIZE).map_err(|error| error.to_string()),
        Some(Some(Cursor::CurseForge(page))) => Ok(page),
        Some(_) => Err("The page belongs to a different catalog.".into()),
    }
}

pub(super) async fn search_window(
    term: String,
    search: &super::SearchRequest,
    page: PageRequest,
) -> Result<SourceWindow, CatalogError> {
    let class = search.kind.curseforge_class();
    let mut request = Search::new(term, page)?.with_class(class)?;
    if let Some(target) = &search.target {
        request = request
            .with_game_version(target.minecraft())?
            .with_loaders(target.curseforge_loaders())?;
    } else {
        if let Some(game) = &search.filters.version {
            request = request.with_game_version(game)?;
        }
        if let Some(loader) = search.filters.loader {
            request = request.with_loaders(vec![loader_type(loader)?])?;
        }
    }
    let tags = &search.filters.tags;
    if !tags.is_empty() {
        let ids = search
            .category_ids
            .get_or_try_init(async || {
                let categories = DesktopCurseForge.categories(Some(class)).await?;
                Ok::<_, CatalogError>(
                    categories
                        .into_iter()
                        .filter(|category| matches_tag(&category.slug, tags))
                        .map(|category| category.id)
                        .collect(),
                )
            })
            .await?;
        if ids.is_empty() {
            return Ok(SourceWindow {
                total: 0,
                next: None,
                items: Vec::new(),
            });
        }
        request = request.with_categories(ids.clone())?;
    }
    let sort = match search.order {
        SearchOrder::Automatic => CurseForgeSort::Popularity,
        SearchOrder::Downloads => CurseForgeSort::TotalDownloads,
        SearchOrder::Follows => CurseForgeSort::Rating,
        SearchOrder::Updated => CurseForgeSort::LastUpdated,
        SearchOrder::Newest => CurseForgeSort::ReleasedDate,
    };
    let page = DesktopCurseForge
        .search(request.with_sort(sort, SortOrder::Descending))
        .await?;
    let next = page.next_request().map(Cursor::CurseForge);
    let total = u64::from(page.accessible_count());
    let mut items: Vec<_> = page.into_items().into_iter().map(project_summary).collect();
    if search.order == SearchOrder::Follows {
        items.sort_by_key(|project| std::cmp::Reverse(project.follows));
    }
    Ok(SourceWindow { total, next, items })
}

fn loader_type(slug: &str) -> Result<ModLoaderType, CatalogError> {
    match slug {
        "fabric" => Ok(ModLoaderType::Fabric),
        "neoforge" => Ok(ModLoaderType::NeoForge),
        "forge" => Ok(ModLoaderType::Forge),
        "quilt" => Ok(ModLoaderType::Quilt),
        _ => Err(CatalogError::InvalidRequest),
    }
}

fn matches_tag(slug: &str, tags: &[&str]) -> bool {
    let kind = match slug {
        "adventure-and-rpg" | "adventure-rpg" => "adventure",
        "small-light" => "lightweight",
        "tech" => "technology",
        "hardcore" => "challenging",
        "combat-pvp" => "combat",
        "performance" | "performance-optimization" => "optimization",
        other => other,
    };
    tags.contains(&kind)
}

async fn project(
    pairs: &PairMap,
    key: &str,
    kind: Option<ProjectKind>,
) -> Result<ProjectDetails, CatalogError> {
    let project = match key.parse::<u32>() {
        Ok(id) => DesktopCurseForge.get_mod(id).await?,
        Err(_) => {
            DesktopCurseForge
                .get_mod_by_slug(key, kind.map(ProjectKind::curseforge_class))
                .await?
        }
    };
    let project_id = project.id;
    let profile = super::ProjectProfile::curseforge(&project);
    let base_url = project
        .links
        .website_url
        .as_deref()
        .and_then(|url| Url::parse(url).ok());
    let mut project = project_summary(project);
    project.identify(pairs);
    let reference = project.source_ref();
    let (description, versions, counterpart) = tokio::join!(
        DesktopCurseForge.description(project_id),
        versions(project_id, PageRequest::new(0, PAGE_SIZE)?),
        pairs.details(&reference, lookup_summary),
    );
    Ok(ProjectDetails {
        preview_target: None,
        matching_release: Ok(None),
        profile,
        project,
        counterpart,
        description: description
            .map(|source| Description {
                source,
                format: DescriptionFormat::Html,
                base_url,
            })
            .map_err(|error| error.to_string()),
        versions: versions.map_err(|error| error.to_string()),
    })
}

pub(super) async fn summary(id: &str) -> Result<ProjectSummary, CatalogError> {
    let id = id.parse().map_err(|_| CatalogError::InvalidRequest)?;
    DesktopCurseForge.get_mod(id).await.map(project_summary)
}

async fn versions(
    project: u32,
    request: PageRequest,
) -> Result<Page<VersionSummary>, CatalogError> {
    let page = DesktopCurseForge.list_files(project, request).await?;
    Ok(Page {
        next: page
            .next_request()
            .map(|page| PageCursor::new(Cursor::CurseForge(page))),
        items: client_versions(page.into_items()),
    })
}

pub(super) fn client_versions(files: Vec<File>) -> Vec<VersionSummary> {
    files
        .into_iter()
        .filter(|file| file.is_server_pack != Some(true))
        .map(version_summary)
        .collect()
}

fn parse_id(id: &str) -> Result<u32, String> {
    id.parse()
        .map_err(|_| "Enter a CurseForge project ID.".into())
}

pub(super) fn project_summary(project: Mod) -> ProjectSummary {
    let tags: Vec<_> = project
        .latest_files
        .iter()
        .flat_map(|file| file.game_versions.iter().cloned())
        .collect();
    ProjectSummary {
        loaders: axlauncher_instance_content::targets::project_loaders(
            &tags,
            &project.latest_files_indexes,
        ),
        published: project.date_released.or(project.date_created),
        source: Provider::CurseForge,
        counterpart: None,
        id: project.id.to_string(),
        slug: Some(project.slug),
        name: project.name,
        summary: project.summary,
        name_zh: None,
        name_en: None,
        downloads: project.download_count,
        // CurseForge reports zero for projects whose likes it does not track.
        follows: project.thumbs_up_count.filter(|count| *count > 0),
        author: project.authors.first().map(|author| author.name.clone()),
        cover_url: project.screenshots.first().map(|screenshot| {
            screenshot
                .thumbnail_url
                .clone()
                .filter(|url| !url.trim().is_empty())
                .unwrap_or_else(|| screenshot.url.clone())
        }),
        updated: project.date_modified,
        categories: project
            .categories
            .into_iter()
            .filter(|category| category.is_class != Some(true))
            .map(|category| category.name)
            .collect(),
        icon_url: project.logo.and_then(|logo| {
            logo.thumbnail_url
                .filter(|url| !url.trim().is_empty())
                .or_else(|| (!logo.url.trim().is_empty()).then_some(logo.url))
        }),
        kinds: project
            .class_id
            .and_then(ProjectKind::from_curseforge)
            .into_iter()
            .collect(),
    }
}

pub(super) async fn local_projects(
    ids: Vec<String>,
    search: &super::SearchRequest,
) -> Result<Vec<ProjectSummary>, CatalogError> {
    let filters = &search.filters;
    let loader = filters.loader.map(loader_type).transpose()?;
    let ids = ids
        .into_iter()
        .filter_map(|id| id.parse().ok())
        .collect::<Vec<_>>();
    let projects = DesktopCurseForge.get_mods(&ids).await?;
    Ok(projects
        .into_iter()
        .filter(|project| {
            project.class_id == Some(search.kind.curseforge_class())
                && (filters.tags.is_empty()
                    || project
                        .categories
                        .iter()
                        .any(|category| matches_tag(&category.slug, &filters.tags)))
                && search.target.as_ref().is_none_or(|target| {
                    matches_files(
                        project,
                        Some(target.minecraft()),
                        &target.curseforge_loaders(),
                    )
                })
                && (filters.version.is_none() && loader.is_none()
                    || matches_files(project, filters.version.as_deref(), loader.as_slice()))
        })
        .map(project_summary)
        .collect())
}

fn matches_files(project: &Mod, version: Option<&str>, loaders: &[ModLoaderType]) -> bool {
    project.latest_files_indexes.iter().any(|file| {
        version.is_none_or(|game| file.game_version == game)
            && (loaders.is_empty()
                || loaders
                    .iter()
                    .any(|loader| file.mod_loader == Some(*loader as u8)))
    }) || project.latest_files.iter().any(|file| {
        version.is_none_or(|game| file.game_versions.iter().any(|value| value == game))
            && matches_loaders(&file.game_versions, loaders)
    })
}

fn matches_loaders(versions: &[String], loaders: &[ModLoaderType]) -> bool {
    use axlauncher_instance_content::targets::{loader_name, loader_tags};
    if loaders.is_empty() {
        return true;
    }
    let tags = loader_tags(versions);
    loaders
        .iter()
        .any(|loader| tags.iter().any(|tag| loader_name(*loader) == tag))
}

pub(super) fn version_summary(file: File) -> VersionSummary {
    let relations = super::model::Relations::curseforge(&file.dependencies);
    let download = VersionFile::curseforge(&file);
    let loaders = axlauncher_instance_content::targets::loader_tags(&file.game_versions);
    let channel = match file.release_type {
        Some(FileReleaseType::Release) => Some(ReleaseChannel::Release),
        Some(FileReleaseType::Beta) => Some(ReleaseChannel::Beta),
        Some(FileReleaseType::Alpha) => Some(ReleaseChannel::Alpha),
        Some(FileReleaseType::Unknown(_)) | None => None,
    };
    VersionSummary {
        relations: relations.all,
        id: file.id.to_string(),
        project_id: file.mod_id.to_string(),
        number: file.display_name,
        date: file.file_date,
        channel,
        game_versions: file.game_versions,
        loaders,
        files: vec![download],
        external_downloads: Vec::new(),
        dependencies: relations.required,
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/content_catalog/curseforge.rs"]
mod tests;
