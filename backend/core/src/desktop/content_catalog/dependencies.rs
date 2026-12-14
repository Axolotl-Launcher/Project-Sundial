// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Direct required dependencies of a catalog release, resolved for one game version and loader.

use std::collections::{BTreeSet, HashMap};

use axlauncher_content_index::{Channel, Target};
use axlauncher_instance_content::targets::{GameTarget, target as loader_target};
use futures::{StreamExt, stream};

use super::{Lookup, ProjectSummary, Provider, ReleaseChannel, SearchTarget, VersionSummary};

mod curseforge;
mod modrinth;

pub(super) use curseforge::required as curseforge_required;
pub(super) use modrinth::required as modrinth_required;

const RELEASE_LOOKUP_CONCURRENCY: usize = 8;

/// A project that a release cannot work without, as published by its catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequiredDependency {
    pub provider: Provider,
    pub project_id: String,
    /// The exact release the author pinned, when the catalog records one.
    pub version_id: Option<String>,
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

/// Whether a dependency can be downloaded for the chosen game version and loader.
#[derive(Clone)]
pub enum DependencyRelease {
    /// The pinned release, or else the newest compatible one, preferring stable releases.
    Compatible(VersionSummary),
    /// The catalog publishes no release for the chosen game version and loader.
    Unavailable,
    /// The catalog could not list this dependency's releases.
    Failed(String),
}

/// What the dependency lookup needs from a selected release and the dialog's choices.
#[derive(Clone)]
pub struct DependencyRequest {
    pub provider: Provider,
    pub dependencies: Vec<RequiredDependency>,
    pub game_version: String,
    /// The loader tag shown on the release, such as `fabric`; `None` skips loader matching.
    pub loader: Option<String>,
}

pub(super) async fn resolve(request: DependencyRequest) -> Result<Lookup, String> {
    let target = search_target(&request.game_version, request.loader.as_deref());
    let dependencies = unique(request.provider, request.dependencies);
    if dependencies.is_empty() {
        return Ok(Lookup::Dependencies(Vec::new()));
    }
    let resolved = match request.provider {
        Provider::Modrinth => modrinth::resolve(dependencies, &target).await,
        Provider::CurseForge => curseforge::resolve(dependencies, &target).await,
        Provider::BbsMc => Ok(Vec::new()),
    }?;
    Ok(Lookup::Dependencies(resolved))
}

/// Loaders that also run the chosen loader's mods count as compatible, such as Fabric under Quilt.
pub(super) fn search_target(game_version: &str, loader: Option<&str>) -> SearchTarget {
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

/// Keeps the first entry for each project of the requested provider, in published order.
pub(super) fn unique(
    provider: Provider,
    dependencies: Vec<RequiredDependency>,
) -> Vec<RequiredDependency> {
    let mut seen = BTreeSet::new();
    dependencies
        .into_iter()
        .filter(|dependency| {
            dependency.provider == provider && seen.insert(dependency.project_id.clone())
        })
        .collect()
}

/// The newest release for the target, preferring a stable release over any prerelease.
pub(super) fn newest_compatible(
    candidates: Vec<VersionSummary>,
    target: &SearchTarget,
) -> Option<VersionSummary> {
    candidates
        .into_iter()
        .filter(|version| fits(version, target))
        .max_by(|left, right| rank(left).cmp(&rank(right)))
}

fn fits(version: &VersionSummary, target: &SearchTarget) -> bool {
    let game = version
        .game_versions
        .iter()
        .any(|game| game == target.minecraft());
    let loader = target.loaders().is_empty()
        || version.loaders.is_empty()
        || version
            .loaders
            .iter()
            .any(|loader| target.loaders().contains(loader));
    game && loader
}

fn rank(version: &VersionSummary) -> (bool, Option<jiff::Timestamp>) {
    let published = version.date.as_deref().and_then(|date| date.parse().ok());
    (version.channel == Some(ReleaseChannel::Release), published)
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
            let project = projects.get(&dependency.project_id);
            ResolvedDependency {
                name: project.map_or_else(
                    || dependency.project_id.clone(),
                    |project| project.name.clone(),
                ),
                icon_url: project.and_then(|project| project.icon_url.clone()),
                dependency,
                release,
            }
        })
        .collect()
}

async fn release(
    dependency: &RequiredDependency,
    pinned: &HashMap<String, VersionSummary>,
    target: &SearchTarget,
    releases: &impl AsyncFn(&str) -> Result<Vec<VersionSummary>, String>,
) -> DependencyRelease {
    let pin = dependency
        .version_id
        .as_ref()
        .and_then(|id| pinned.get(id))
        .filter(|version| version.project_id == dependency.project_id);
    if let Some(version) = pin {
        return DependencyRelease::Compatible(version.clone());
    }
    match releases(&dependency.project_id).await {
        Ok(candidates) => newest_compatible(candidates, target).map_or(
            DependencyRelease::Unavailable,
            DependencyRelease::Compatible,
        ),
        Err(error) => DependencyRelease::Failed(error),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/content_catalog/dependencies.rs"]
mod tests;
