// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Which game versions and loaders the download dialog offers, and which
//! release a choice selects. Pure functions over release facts, so tests
//! need no catalog.

use axlauncher_core::desktop::content_catalog::{ReleaseChannel, VersionSummary};

/// What the version and loader choices need to know about one release.
pub(in crate::discover) struct ReleaseFacts<'a> {
    pub(in crate::discover) games: &'a [String],
    pub(in crate::discover) loaders: &'a [String],
    pub(in crate::discover) stable: bool,
}

impl<'a> ReleaseFacts<'a> {
    pub(super) fn of(version: &'a VersionSummary) -> Self {
        Self {
            games: &version.game_versions,
            loaders: &version.loaders,
            stable: version.channel == Some(ReleaseChannel::Release),
        }
    }
}

/// Every released game version, newest first by version number.
pub(super) fn game_choices(releases: &[ReleaseFacts<'_>]) -> Vec<String> {
    let mut games: Vec<String> = Vec::new();
    let versions = releases.iter().flat_map(|release| release.games);
    for game in versions.filter(|game| is_game_version(game)) {
        if !games.contains(game) {
            games.push(game.clone());
        }
    }
    games.sort_by_key(|game| std::cmp::Reverse(version_key(game)));
    games
}

/// The numeric parts of a game version, so 1.21.10 sorts after 1.21.9.
fn version_key(version: &str) -> Vec<u32> {
    version
        .split('.')
        .map(|part| part.parse().unwrap_or_default())
        .collect()
}

/// Loaders with a release for `game`, first appearance first.
pub(super) fn loader_choices(releases: &[ReleaseFacts<'_>], game: Option<&str>) -> Vec<String> {
    let mut loaders: Vec<String> = Vec::new();
    let fitting = releases
        .iter()
        .filter(|release| game.is_some_and(|game| release.games.iter().any(|item| item == game)));
    for loader in fitting.flat_map(|release| release.loaders) {
        if !loaders.contains(loader) {
            loaders.push(loader.clone());
        }
    }
    loaders
}

/// Whether a catalog tag names a Minecraft version. CurseForge lists
/// environments and loaders, such as "Client" or "NeoForge", beside them.
/// Snapshots and pre-releases carry letters and are left out too.
pub(super) fn is_game_version(tag: &str) -> bool {
    !tag.is_empty() && tag.chars().all(|part| part.is_ascii_digit() || part == '.')
}

/// The first game version of the newest stable release, or of the newest one.
pub(super) fn default_game(releases: &[ReleaseFacts<'_>]) -> Option<String> {
    releases
        .iter()
        .find(|release| release.stable)
        .or(releases.first())
        .and_then(|release| {
            release
                .games
                .iter()
                .find(|game| is_game_version(game))
                .cloned()
        })
}

/// The newest release for the game version and loader, stable before pre-release.
pub(super) fn pick_release(
    releases: &[ReleaseFacts<'_>],
    game: Option<&str>,
    loader: Option<&str>,
) -> Option<usize> {
    let fits = |release: &ReleaseFacts<'_>| {
        game.is_some_and(|game| release.games.iter().any(|item| item == game))
            && loader.is_none_or(|loader| release.loaders.iter().any(|item| item == loader))
    };
    let mut fitting = releases
        .iter()
        .enumerate()
        .filter(|(_, release)| fits(release));
    let first = fitting.clone().next().map(|(index, _)| index);
    fitting
        .find(|(_, release)| release.stable)
        .map(|(index, _)| index)
        .or(first)
}
