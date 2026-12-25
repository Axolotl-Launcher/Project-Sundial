// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Required dependencies of a catalog release, resolved for one game version and loader.

use std::collections::HashMap;

use axlauncher_content_index::{Channel, Target};
use axlauncher_instance_content::operations::DependencyRank;
use axlauncher_instance_content::targets::{GameTarget, target as loader_target};
use futures::{StreamExt, stream};

use super::{
    Lookup, Page, ProjectSummary, Provider, ReleaseChannel, RequiredDependency, SearchTarget,
    VersionFile, VersionSummary,
};

mod curseforge;
mod graph;
mod modrinth;
pub(super) mod relations;

const RELEASE_LOOKUP_CONCURRENCY: usize = 8;

/// A bundle always starts with the root file and includes every required file.
pub fn bundle_files(
    root: &VersionSummary,
    dependencies: &[ResolvedDependency],
) -> Option<Vec<VersionFile>> {
    let mut files = vec![root.primary_download()?.clone()];
    for dependency in dependencies {
        files.push(dependency.primary_download()?.clone());
    }
    Some(files)
}

/// One required dependency with the release that fits the chosen game version and loader.
#[non_exhaustive]
#[derive(Clone)]
pub struct ResolvedDependency {
    pub dependency: RequiredDependency,
    /// The project title, or its ID when the catalog no longer lists the project.
    pub name: String,
    pub icon_url: Option<String>,
    pub release: DependencyRelease,
}

impl ResolvedDependency {
    pub fn primary_download(&self) -> Option<&VersionFile> {
        match &self.release {
            DependencyRelease::Compatible(version) => version.primary_download(),
            DependencyRelease::Unavailable | DependencyRelease::Failed(_) => None,
        }
    }

    /// A missing version-only pin has its own identity even without project metadata.
    pub fn key(&self) -> String {
        match &self.dependency.project_id {
            Some(project) => format!("project:{project}"),
            None => format!(
                "version:{}",
                self.dependency.version_id.as_deref().unwrap_or_default()
            ),
        }
    }
}

/// Whether a dependency can be downloaded for the chosen game version and loader.
#[derive(Clone)]
pub enum DependencyRelease {
    /// The exact compatible pin or the newest compatible release for an unpinned requirement.
    Compatible(Box<VersionSummary>),
    /// The catalog publishes no release for the chosen game version and loader.
    Unavailable,
    /// The catalog could not list this dependency's releases.
    Failed(String),
}

/// What the dependency lookup needs from a selected release and the dialog's choices.
#[derive(Clone)]
pub struct DependencyRequest {
    pub provider: Provider,
    pub root: Box<VersionSummary>,
    pub game_version: String,
    /// The loader tag shown on the release, such as `fabric`; `None` skips loader matching.
    pub loader: Option<String>,
}

pub(super) async fn resolve(request: DependencyRequest) -> Result<Lookup, String> {
    let target = search_target(&request.game_version, request.loader.as_deref());
    let provider = request.provider;
    let resolved = graph::resolve(
        provider,
        &request.root,
        async |dependencies| match provider {
            Provider::Modrinth => modrinth::resolve(dependencies, &target).await,
            Provider::CurseForge => curseforge::resolve(dependencies, &target).await,
            Provider::BbsMc => Err("BBSMC does not support dependency lookups.".into()),
        },
    )
    .await?;
    Ok(Lookup::Dependencies(resolved))
}

/// Loaders that also run the chosen loader's mods count as compatible, such as Fabric under Quilt.
pub fn search_target(game_version: &str, loader: Option<&str>) -> SearchTarget {
    let game = GameTarget {
        minecraft: game_version.to_owned(),
        loader: loader.map(str::to_owned),
    };
    let target = loader_target(&game).unwrap_or_else(|| {
        Target::new(
            loader.map(str::to_owned).into_iter().collect(),
            game.minecraft,
            Channel::Release,
        )
    });
    SearchTarget::from_instance(target)
}

/// The newest release for the target, preferring a stable release over any prerelease.
pub(super) fn newest_compatible(
    candidates: Vec<VersionSummary>,
    target: &SearchTarget,
    provider: Provider,
) -> Option<VersionSummary> {
    candidates
        .into_iter()
        .filter(|version| target.matches_release(provider, version, true))
        .max_by(|left, right| rank(left).cmp(&rank(right)))
}

fn rank(version: &VersionSummary) -> (bool, Option<jiff::Timestamp>) {
    let published = version.date.as_deref().and_then(|date| date.parse().ok());
    (version.channel == Some(ReleaseChannel::Release), published)
}

pub(super) async fn matching_child(
    provider: Provider,
    id: &str,
    target: &SearchTarget,
) -> Result<Option<VersionSummary>, String> {
    let releases = match provider {
        Provider::Modrinth => modrinth::releases(id, target)
            .await
            .map_err(|e| e.to_string())?,
        Provider::CurseForge => curseforge::releases(id, target)
            .await
            .map_err(|e| e.to_string())?,
        Provider::BbsMc => return Ok(None),
    };
    Ok(newest_compatible(releases, target, provider))
}

pub(super) async fn preview_release(
    project: &ProjectSummary,
    page: &Page<VersionSummary>,
    target: &SearchTarget,
) -> Result<Option<VersionSummary>, String> {
    preview_with(project, page, target, async || match project.source {
        Provider::Modrinth => modrinth::releases(&project.id, target)
            .await
            .map_err(|error| error.to_string()),
        Provider::CurseForge => curseforge::releases(&project.id, target)
            .await
            .map_err(|error| error.to_string()),
        Provider::BbsMc => Ok(Vec::new()),
    })
    .await
}

async fn preview_with(
    project: &ProjectSummary,
    page: &Page<VersionSummary>,
    target: &SearchTarget,
    filtered: impl AsyncFnOnce() -> Result<Vec<VersionSummary>, String>,
) -> Result<Option<VersionSummary>, String> {
    let provider = project.source;
    let current = page
        .items
        .iter()
        .filter(|version| {
            version.project_id == project.id && target.matches_release(provider, version, false)
        })
        .max_by_key(|version| rank(version));
    if current.is_some() || page.next.is_none() {
        return Ok(current.cloned());
    }
    let mut releases = filtered().await?;
    releases.retain(|version| version.project_id == project.id);
    Ok(newest_compatible(releases, target, provider))
}

/// Catalog data fetched in bulk before each dependency's own release listing.
pub(super) struct Prefetched {
    pub projects: HashMap<String, ProjectSummary>,
    pub pinned: HashMap<String, VersionSummary>,
}

/// Pairs each dependency with its project and release, listing releases only where no pin applies.
pub(super) async fn assemble(
    dependencies: Vec<RequiredDependency>,
    prefetched: Prefetched,
    target: &SearchTarget,
    releases: impl AsyncFn(&str) -> Result<Vec<VersionSummary>, String>,
) -> Vec<ResolvedDependency> {
    let Prefetched { projects, pinned } = prefetched;
    let releases = &releases;
    let pinned = &pinned;
    let entries: Vec<_> = stream::iter(dependencies)
        .map(|dependency| async move {
            let release = release(&dependency, pinned, target, releases).await;
            (dependency, release)
        })
        .buffered(RELEASE_LOOKUP_CONCURRENCY)
        .collect()
        .await;
    entries
        .into_iter()
        .map(|(dependency, release)| {
            let project = dependency
                .project_id
                .as_ref()
                .and_then(|id| projects.get(id));
            ResolvedDependency {
                name: project.map_or_else(
                    || {
                        dependency
                            .project_id
                            .clone()
                            .or_else(|| dependency.version_id.clone())
                            .unwrap_or_default()
                    },
                    |project| project.name.clone(),
                ),
                icon_url: project.and_then(|project| project.icon_url.clone()),
                dependency,
                release,
            }
        })
        .collect()
}

#[derive(Default)]
struct RequiredVersions(Option<(DependencyRank, VersionSummary)>);

impl RequiredVersions {
    fn consider(&mut self, version: VersionSummary, target: &SearchTarget, provider: Provider) {
        if !target.matches_release(provider, &version, false) {
            return;
        }
        let channel = version.channel.map(|channel| match channel {
            ReleaseChannel::Release => Channel::Release,
            ReleaseChannel::Beta => Channel::Beta,
            ReleaseChannel::Alpha => Channel::Alpha,
        });
        let published = version
            .date
            .as_deref()
            .and_then(|date| date.parse::<jiff::Timestamp>().ok())
            .and_then(|date| date.as_nanosecond().try_into().ok());
        let primary = version.files.len() == 1 || version.files.iter().any(VersionFile::is_primary);
        let rank = DependencyRank::new(channel, &target.0, &version.loaders, primary, published);
        if self
            .0
            .as_ref()
            .is_none_or(|(best, current)| rank.key(&version.id) < best.key(&current.id))
        {
            self.0 = Some((rank, version));
        }
    }

    fn best(self) -> Option<VersionSummary> {
        self.0.map(|(_, version)| version)
    }
}

async fn release(
    dependency: &RequiredDependency,
    pinned: &HashMap<String, VersionSummary>,
    target: &SearchTarget,
    releases: &impl AsyncFn(&str) -> Result<Vec<VersionSummary>, String>,
) -> DependencyRelease {
    let Some(project) = dependency.project_id.as_deref() else {
        return DependencyRelease::Unavailable;
    };
    if let Some(id) = &dependency.version_id {
        return pinned
            .get(id)
            .filter(|version| {
                version.project_id == project
                    && target.matches_release(dependency.provider, version, false)
            })
            .cloned()
            .map_or(DependencyRelease::Unavailable, |version| {
                DependencyRelease::Compatible(Box::new(version))
            });
    }
    match releases(project).await {
        Ok(candidates) => {
            let mut versions = RequiredVersions::default();
            for version in candidates
                .into_iter()
                .filter(|version| version.project_id == project)
            {
                versions.consider(version, target, dependency.provider);
            }
            versions.best()
        }
        .map_or(DependencyRelease::Unavailable, |version| {
            DependencyRelease::Compatible(Box::new(version))
        }),
        Err(error) => DependencyRelease::Failed(error),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/content_catalog/dependencies.rs"]
mod tests;
