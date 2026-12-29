// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop browsing and file identification across the remote content catalogs.

use std::time::Duration;

use super::data::DataRoot;
use super::events::DesktopEvents;
use super::on_current_runtime;

mod aggregate;
mod bbsmc;
mod bundle;
mod curseforge;
mod dependencies;
pub mod desktop_service;
mod download;
pub(in crate::desktop) mod equivalences;
mod identity;
pub mod images;
pub use axlauncher_content_catalog::modgrade::{
    Error as ModgradeError, Project as ModgradeProject, Report as ModgradeReport,
    Status as ModgradeStatus,
};

pub fn modgrade_report(
    runtime: &super::DesktopRuntime,
    key: ModgradeProject,
) -> Result<Option<ModgradeReport>, ModgradeError> {
    if !super::system_access::enabled() {
        return Err(ModgradeError::Unavailable);
    }
    runtime
        .wait_background(axlauncher_content_catalog::modgrade::lookup(key))
        .map_err(|_| ModgradeError::Unavailable)?
}

pub use axlauncher_content_catalog::news::{
    Article as NewsArticle, Body as NewsBody, Error as NewsError, Page as NewsPage,
};

pub fn minecraft_news(runtime: &super::DesktopRuntime, number: u32) -> Result<NewsPage, NewsError> {
    runtime
        .wait_background(axlauncher_content_catalog::news::page(number))
        .map_err(|_| NewsError::Unavailable)?
}

pub fn minecraft_article(
    runtime: &super::DesktopRuntime,
    url: &str,
) -> Result<NewsBody, NewsError> {
    let url = url.to_owned();
    runtime
        .wait_background(async move { axlauncher_content_catalog::news::read(&url).await })
        .map_err(|_| NewsError::Unavailable)?
}

pub use axlauncher_content_catalog::wallpapers::{
    COLLECTION as WALLPAPER_SITE, Error as WallpaperError, Wallpaper,
};

pub fn minecraft_wallpapers(
    runtime: &super::DesktopRuntime,
) -> Result<Vec<Wallpaper>, WallpaperError> {
    runtime
        .wait_background(axlauncher_content_catalog::wallpapers::list())
        .map_err(|_| WallpaperError::Unavailable)?
}
mod model;
mod modrinth;
pub(super) use modrinth::gallery_cover;
pub mod modrinth_service;
mod names;
mod sources;
pub use dependencies::relations::{
    PackPage, RelatedProject, containing_packs, indirect_relations, related_projects,
};
pub use dependencies::search_target as dependency_target;

pub use axlauncher_content_catalog::bbsmc::{DownloadSite, ExternalDownload};
pub use bundle::{
    SaveOutcome, SaveReport, SaveTarget, SavedFile, save_files, suggested_archive_name,
};
pub use dependencies::{DependencyRelease, DependencyRequest, ResolvedDependency, bundle_files};
pub use download::{CatalogDownloadError, VersionFile};
use model::Cursor;
pub use model::{
    Contributor, Description, DescriptionFormat, Page, PageCursor, ProjectDetails, ProjectKind,
    ProjectLink, ProjectProfile, ProjectSummary, Relation, RelationKind, ReleaseChannel,
    RequiredDependency, SkipReason, SourceStatus, VersionSummary,
};

/// Maximum projects or releases displayed on one discovery page.
pub const PAGE_SIZE: u8 = 16;
const SOURCE_TIMEOUT: Duration = Duration::from_secs(10);
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(25);

/// Stops in-flight catalog lookups when desktop shutdown begins.
pub(super) fn cancel(events: &DesktopEvents) {
    events.cancel_services();
}

/// Releases catalog work during desktop shutdown.
pub(super) fn shutdown(events: &DesktopEvents) {
    events.cancel_services();
}

/// Drops cached catalog clients when the desktop service terminates.
pub(super) fn terminal() {
    desktop_service::clear_caches();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Provider {
    Modrinth,
    CurseForge,
    BbsMc,
}

impl Provider {
    /// Only providers that support instance content have an installed platform identity.
    pub fn platform(self) -> Option<axlauncher_domain::content::Platform> {
        use axlauncher_domain::content::Platform;
        match self {
            Self::Modrinth => Some(Platform::Modrinth),
            Self::CurseForge => Some(Platform::CurseForge),
            Self::BbsMc => None,
        }
    }
}

impl From<axlauncher_domain::content::Platform> for Provider {
    fn from(platform: axlauncher_domain::content::Platform) -> Self {
        match platform {
            axlauncher_domain::content::Platform::Modrinth => Self::Modrinth,
            axlauncher_domain::content::Platform::CurseForge => Self::CurseForge,
        }
    }
}

#[derive(Clone)]
pub enum Query {
    Search {
        scope: SearchScope,
        filters: SearchFilters,
        target: Option<SearchTarget>,
        term: String,
        kind: ProjectKind,
        order: SearchOrder,
        cursor: Option<PageCursor>,
    },
    Project {
        provider: Provider,
        key: String,
        kind: Option<ProjectKind>,
        preview_target: Option<SearchTarget>,
    },
    Versions {
        provider: Provider,
        project_id: String,
        cursor: Option<PageCursor>,
    },
    /// All required dependencies of a release, including indirect requirements.
    Dependencies(DependencyRequest),
}

/// The game and compatible loaders used to scope a catalog search to an instance.
#[derive(Clone)]
pub struct SearchTarget(axlauncher_content_index::Target);

impl SearchTarget {
    pub(in crate::desktop) fn from_instance(target: axlauncher_content_index::Target) -> Self {
        Self(target)
    }

    pub fn minecraft(&self) -> &str {
        self.0.minecraft()
    }
    pub fn loaders(&self) -> &[String] {
        self.0.loaders()
    }
    fn matches_release(
        &self,
        provider: Provider,
        version: &VersionSummary,
        filtered: bool,
    ) -> bool {
        if self.loaders().is_empty() {
            return version
                .game_versions
                .iter()
                .any(|game| game == self.minecraft());
        }
        provider.platform().is_some_and(|platform| {
            let loader_filtered = filtered
                && version.loaders.is_empty()
                && provider == Provider::CurseForge
                && !self.curseforge_loaders().is_empty();
            axlauncher_instance_content::targets::matches_release(
                platform,
                &version.game_versions,
                &version.loaders,
                &self.0,
                loader_filtered,
            )
        })
    }
    fn curseforge_loaders(&self) -> Vec<super::curseforge::ModLoaderType> {
        axlauncher_instance_content::targets::curseforge(&self.0)
    }
}

/// The catalogs selected for a discovery search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchScope {
    All,
    Primary,
    Only(Provider),
}

impl SearchScope {
    pub(super) fn includes(self, provider: Provider) -> bool {
        match self {
            Self::All => true,
            Self::Primary => provider != Provider::BbsMc,
            Self::Only(selected) => selected == provider,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchFilters {
    pub version: Option<String>,
    pub loader: Option<&'static str>,
    pub tags: Vec<&'static str>,
}

struct SearchRequest {
    category_ids: tokio::sync::OnceCell<Vec<u32>>,
    scope: SearchScope,
    filters: SearchFilters,
    target: Option<SearchTarget>,
    term: String,
    kind: ProjectKind,
    order: SearchOrder,
}

/// Ranking for discovery results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchOrder {
    Automatic,
    Downloads,
    Follows,
    Updated,
    Newest,
}

pub enum Lookup {
    Search {
        page: Page<ProjectSummary>,
        sources: Vec<(Provider, SourceStatus)>,
        /// Reachable hits after known duplicates are merged. Unread hits can still overlap.
        total: u64,
        /// One-based page and zero-based result positions can diverge after short pages.
        number: usize,
        offset: usize,
    },
    Project(Box<ProjectDetails>),
    Versions(Page<VersionSummary>),
    /// Required projects in breadth-first order, including unresolved releases.
    Dependencies(Vec<ResolvedDependency>),
}

pub(super) fn read_lookup(
    paths: Option<DataRoot>,
    query: Query,
    cancelled: impl Future<Output = ()>,
) -> Result<Lookup, String> {
    on_current_runtime(async {
        let request = read(paths.as_ref(), query);
        tokio::select! {
            biased;
            () = cancelled => Err("Lookup cancelled.".into()),
            result = tokio::time::timeout(LOOKUP_TIMEOUT, request) => {
                result.map_err(|_| "The catalog lookup timed out.".to_owned())?
            }
        }
    })
    .map_err(|error| error.to_string())?
}

pub(super) async fn read(paths: Option<&DataRoot>, query: Query) -> Result<Lookup, String> {
    let provider = match query {
        Query::Search {
            scope,
            filters,
            target,
            term,
            kind,
            order,
            cursor,
        } => {
            let request = SearchRequest {
                category_ids: tokio::sync::OnceCell::new(),
                scope,
                filters,
                target,
                term,
                kind,
                order,
            };
            return aggregate::search(request, cursor, paths).await;
        }
        Query::Dependencies(request) => return dependencies::resolve(request).await,
        Query::Project { provider, .. } | Query::Versions { provider, .. } => provider,
    };
    read_project(paths, provider, query).await
}

async fn read_project(
    paths: Option<&DataRoot>,
    provider: Provider,
    query: Query,
) -> Result<Lookup, String> {
    let preview_target = match &query {
        Query::Project { preview_target, .. } => preview_target.clone(),
        _ => None,
    };
    let names = matches!(query, Query::Project { .. })
        .then(|| names::cached_names(paths))
        .flatten();
    let pairs = identity::PairMap::from_names(names.as_deref());
    let mut result = match provider {
        Provider::Modrinth => modrinth::query(paths.map(|paths| &paths.0), &pairs, query).await,
        Provider::CurseForge => curseforge::query(&pairs, query).await,
        Provider::BbsMc => bbsmc::query(query).await,
    }?;
    if let Lookup::Project(details) = &mut result
        && let Some(target) = preview_target
        && let Ok(page) = &details.versions
    {
        details.matching_release =
            dependencies::preview_release(&details.project, page, &target).await;
        // The project metadata may list only recent files, even when an older release matches.
        let games = &mut details.profile.games;
        if matches!(details.matching_release, Ok(Some(_)))
            && !games.iter().any(|game| game == target.minecraft())
        {
            games.push(target.minecraft().to_owned());
        }
        details.preview_target = Some(target);
    }
    if let Lookup::Project(details) = &mut result
        && let Some(names) = names
    {
        names::describe_project(&names, &mut details.project);
        if let Some(counterpart) = &mut details.counterpart {
            names::describe_project(&names, counterpart);
        }
    }
    Ok(result)
}

pub(super) async fn lookup_summary(provider: Provider, id: &str) -> Result<ProjectSummary, String> {
    match provider {
        Provider::Modrinth => modrinth::summary(id)
            .await
            .map_err(|error| error.to_string()),
        Provider::CurseForge => curseforge::summary(id)
            .await
            .map_err(|error| error.to_string()),
        Provider::BbsMc => Err("BBSMC has no counterpart.".into()),
    }
}
