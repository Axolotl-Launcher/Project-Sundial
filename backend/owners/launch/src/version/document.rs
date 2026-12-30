// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Reads Minecraft version documents from the game tree.

use std::path::PathBuf;
use std::{fs, io};

use axlauncher_domain::is_version_id;
use axlauncher_storage::{GameDir, GameLayout, VersionPath};
use serde::Deserialize;

#[path = "assets.rs"]
pub(crate) mod assets;

pub use axlauncher_domain::minecraft_version::{
    Argument, Arguments, Artifact, AssetIndex, DataEntry, Downloads, GameDownload, JavaVersion,
    LaunchProfile as Version, Library, LibraryDownloads, Logging, LoggingClient, LoggingFile,
    OsRule, Processor, Rule, ValueOrValues, maven_path,
};

/// Why a version document could not be used.
#[derive(Debug)]
pub enum VersionError {
    InvalidId {
        id: String,
    },
    Read {
        path: PathBuf,
        source: io::Error,
    },
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
}

impl std::fmt::Display for VersionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidId { id } => write!(
                formatter,
                "invalid version id `{id}`: expected one directory name"
            ),
            Self::Read { path, source } => {
                write!(formatter, "cannot read {}: {source}", path.display())
            }
            Self::Parse { path, source } => {
                write!(formatter, "cannot parse {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for VersionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidId { .. } => None,
            Self::Read { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
        }
    }
}

/// Reads the version document in a game tree without resolving its parents.
// no-trace: reads a local version document; desktop launching owns the operation span.
pub fn load(game: &GameDir, id: &str) -> Result<Version, VersionError> {
    let version: Version = read_document(game, id)?;
    for candidate in [
        Some(version.id.as_str()),
        version.jar.as_deref(),
        version.inherits_from.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if !is_version_id(candidate) {
            return Err(VersionError::InvalidId {
                id: candidate.to_owned(),
            });
        }
    }
    Ok(version)
}

/// The original game's publication date, independent of the loader's build.
pub(crate) fn release_time(game: &GameDir, id: &str) -> Result<Option<String>, VersionError> {
    #[derive(Deserialize)]
    struct Publication {
        #[serde(rename = "releaseTime")]
        release_time: Option<String>,
    }

    read_document::<Publication>(game, id).map(|publication| publication.release_time)
}

pub fn read_document<T: serde::de::DeserializeOwned>(
    game: &GameDir,
    id: &str,
) -> Result<T, VersionError> {
    let path = document_path(game, id)?;
    let bytes = fs::read(&path).map_err(|source| VersionError::Read {
        path: path.clone(),
        source,
    })?;
    serde_json::from_slice(&bytes).map_err(|source| VersionError::Parse { path, source })
}

/// The canonical document or the single JSON file in a renamed Minecraft folder.
// no-trace: resolves a local version document path; desktop launching owns the operation span.
pub fn document_path(game: &GameDir, id: &str) -> Result<PathBuf, VersionError> {
    if !is_version_id(id) {
        return Err(VersionError::InvalidId { id: id.to_owned() });
    }
    let path = game.version_path(id, VersionPath::Document);
    if !matches!(game.layout(), GameLayout::Minecraft { .. }) {
        return Ok(path);
    }
    assets::minecraft_document(&path).map_err(|source| VersionError::Read { path, source })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/launch/src/version/document.rs"]
mod tests;
