// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use url::Url;

use super::{
    ExternalDownload, Provider, VersionFile,
    identity::{PairMap, SourceRef},
};

mod cursor;
mod fusion;
mod kind;
mod profile;
pub use kind::ProjectKind;
pub use profile::{Contributor, ProjectLink, ProjectProfile};

pub use cursor::PageCursor;
pub(super) use cursor::{Cursor, Pending, SearchCursor};
pub(super) use fusion::Take;

/// All catalog relationships for display, independent of the installer's required files.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Relation {
    pub kind: RelationKind,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RelationKind {
    Required,
    Optional,
    Embedded,
    Incompatible,
    Tool,
    Included,
}

impl Relation {
    fn modrinth(dep: &axlauncher_spi::modrinth::VersionDependency) -> Option<Self> {
        use axlauncher_spi::modrinth::DependencyType;
        let kind = match dep.dependency_type {
            DependencyType::Required => RelationKind::Required,
            DependencyType::Optional => RelationKind::Optional,
            DependencyType::Embedded => RelationKind::Embedded,
            DependencyType::Incompatible => RelationKind::Incompatible,
        };
        (dep.project_id.is_some() || dep.version_id.is_some()).then(|| Self {
            kind,
            project_id: dep.project_id.clone(),
            version_id: dep.version_id.clone(),
        })
    }

    fn curseforge(dep: &crate::desktop::curseforge::FileDependency) -> Option<Self> {
        let kind = match dep.relation_type {
            1 => RelationKind::Embedded,
            2 => RelationKind::Optional,
            3 => RelationKind::Required,
            4 => RelationKind::Tool,
            5 => RelationKind::Incompatible,
            6 => RelationKind::Included,
            _ => return None,
        };
        Some(Self {
            kind,
            project_id: Some(dep.mod_id.to_string()),
            version_id: None,
        })
    }
}

/// A project that a release cannot work without, as published by its catalog.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequiredDependency {
    pub provider: Provider,
    pub project_id: Option<String>,
    /// The exact release the author pinned, when the catalog records one.
    pub version_id: Option<String>,
}

pub(super) struct Relations {
    pub(super) required: Vec<RequiredDependency>,
    pub(super) all: Vec<Relation>,
}

impl Relations {
    pub(super) fn modrinth(dependencies: &[axlauncher_spi::modrinth::VersionDependency]) -> Self {
        Self::new(
            Provider::Modrinth,
            dependencies.iter().filter_map(Relation::modrinth).collect(),
        )
    }

    pub(super) fn curseforge(dependencies: &[crate::desktop::curseforge::FileDependency]) -> Self {
        Self::new(
            Provider::CurseForge,
            dependencies
                .iter()
                .filter_map(Relation::curseforge)
                .collect(),
        )
    }

    fn new(provider: Provider, all: Vec<Relation>) -> Self {
        let required = all
            .iter()
            .filter(|link| link.kind == RelationKind::Required)
            .map(|link| RequiredDependency {
                provider,
                project_id: link.project_id.clone(),
                version_id: link.version_id.clone(),
            })
            .collect();
        Self { required, all }
    }
}

/// The outcome of a source participating in this search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceStatus {
    Ok,
    Failed(String),
    Skipped(SkipReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    MissingApiKey,
}

pub(super) struct SourceWindow {
    pub items: Vec<ProjectSummary>,
    pub next: Option<Cursor>,
    pub total: u64,
}

#[non_exhaustive]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<PageCursor>,
}

#[non_exhaustive]
#[derive(Clone)]
pub struct ProjectSummary {
    pub source: Provider,
    pub counterpart: Option<(Provider, String)>,
    pub id: String,
    pub slug: Option<String>,
    pub name: String,
    pub summary: String,
    pub icon_url: Option<String>,
    /// The project's own showcase image for a grid cover.
    pub cover_url: Option<String>,
    /// The display name of the project's owner.
    pub author: Option<String>,
    pub kinds: Vec<ProjectKind>,
    pub name_zh: Option<String>,
    pub name_en: Option<String>,
    /// Lifetime downloads as reported by the catalog.
    pub downloads: Option<u64>,
    /// Followers on Modrinth or likes on CurseForge, when the catalog reports them.
    pub follows: Option<u64>,
    /// When the project last changed, as an RFC 3339 timestamp.
    pub updated: Option<String>,
    pub(super) published: Option<String>,
    pub loaders: Vec<String>,
    /// Catalog categories: Modrinth slugs or CurseForge display names.
    pub categories: Vec<String>,
}

impl ProjectSummary {
    pub(super) fn source_ref(&self) -> SourceRef {
        SourceRef(self.source, self.id.clone())
    }

    pub(super) fn identify(&mut self, pairs: &PairMap) {
        self.counterpart = pairs
            .counterpart(&self.source_ref())
            .map(|other| (other.0, other.1.clone()));
    }
}

#[non_exhaustive]
pub struct ProjectDetails {
    pub project: ProjectSummary,
    pub profile: ProjectProfile,
    pub counterpart: Option<ProjectSummary>,
    pub description: Result<Description, String>,
    pub versions: Result<Page<VersionSummary>, String>,
    pub preview_target: Option<super::SearchTarget>,
    /// A target-specific preview, independent of pagination in the full project view.
    pub matching_release: Result<Option<VersionSummary>, String>,
}

#[non_exhaustive]
pub struct Description {
    pub source: String,
    pub format: DescriptionFormat,
    pub base_url: Option<Url>,
}

#[derive(Clone, Copy)]
pub enum DescriptionFormat {
    Markdown,
    Html,
}

/// The channel published by a catalog for a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseChannel {
    Release,
    Beta,
    Alpha,
}

impl From<axlauncher_spi::modrinth::VersionType> for ReleaseChannel {
    fn from(channel: axlauncher_spi::modrinth::VersionType) -> Self {
        use axlauncher_spi::modrinth::VersionType;
        match channel {
            VersionType::Release => Self::Release,
            VersionType::Beta => Self::Beta,
            VersionType::Alpha => Self::Alpha,
        }
    }
}

#[non_exhaustive]
#[derive(Clone)]
pub struct VersionSummary {
    pub id: String,
    pub project_id: String,
    pub number: String,
    pub date: Option<String>,
    pub channel: Option<ReleaseChannel>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub files: Vec<VersionFile>,
    pub(in crate::desktop) external_downloads: Vec<ExternalDownload>,
    /// Projects this release directly requires; empty for catalogs without file downloads.
    pub dependencies: Vec<RequiredDependency>,
    pub relations: Vec<Relation>,
}

impl VersionSummary {
    pub fn primary_file(&self) -> Option<&VersionFile> {
        self.files
            .iter()
            .find(|file| file.is_primary())
            .or_else(|| self.files.first())
    }

    pub fn primary_download(&self) -> Option<&VersionFile> {
        self.primary_file().filter(|file| file.download_available())
    }

    /// Links that let the browser download an archive for the selected version.
    pub fn external_downloads(&self) -> &[ExternalDownload] {
        &self.external_downloads
    }
}
