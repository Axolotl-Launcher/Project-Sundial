//! File plans, progress and local readiness shared by installation and launch.

use std::path::Path;

use axlauncher_download_spi::{DownloadOutcome, MissingFile};
use axlauncher_launch::version::{AssetIndex, Version};
use axlauncher_launch::{Target, classpath};
use axlauncher_network::verify;
use axlauncher_network_spi::FetchError;
use axlauncher_storage::{AssetPath, GameDir, GameLayout, ResourceLinker, VersionPath};
use serde::{Deserialize, Serialize};

use crate::assets::{self, AssetIndexDocument};

/// The phase and file counts a caller can display during installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Progress {
    Version,
    Loader,
    Java,
    RuntimeFiles { processed: usize, total: usize },
    Processors,
    CheckingFiles,
    Downloading { processed: usize, total: usize },
    Finishing,
}

/// The outcome of preparing files absent from a version's game tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub requested: usize,
    pub written: usize,
    pub failures: Vec<String>,
}

impl Prepared {
    pub fn is_complete(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Why an asset index could not be used.
#[derive(Debug)]
pub enum PrepareError {
    AssetIndex { id: String, source: FetchError },
    AssetIndexUnreadable { id: String, reason: String },
}

impl std::fmt::Display for PrepareError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AssetIndex { id, source } => {
                write!(formatter, "cannot fetch asset index {id}: {source}")
            }
            Self::AssetIndexUnreadable { id, reason } => {
                write!(formatter, "cannot read asset index {id}: {reason}")
            }
        }
    }
}

impl std::error::Error for PrepareError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::AssetIndex { source, .. } => Some(source),
            Self::AssetIndexUnreadable { .. } => None,
        }
    }
}

pub fn parse_index(index: &AssetIndex, bytes: &[u8]) -> Result<AssetIndexDocument, PrepareError> {
    if let Some(hash) = &index.sha1
        && !verify(bytes, hash)
    {
        return Err(index_error(index, "SHA-1 mismatch"));
    }
    AssetIndexDocument::parse(bytes).map_err(|error| index_error(index, error))
}

/// Reads the index Minecraft will use from a shared tree, where modpacks can
/// replace an index under the same ID. Axolotl's own cache verifies the digest.
pub fn parse_local_index(
    game_root: &GameDir,
    index: &AssetIndex,
    bytes: &[u8],
) -> Result<AssetIndexDocument, PrepareError> {
    if matches!(game_root.layout(), GameLayout::Minecraft { .. }) {
        return parse_unverified_minecraft_index(index, bytes);
    }
    parse_index(index, bytes)
}

#[axlauncher_attributes::compat(
    reason = "External .minecraft modpacks and launchers can replace a shared asset index in place without updating assetIndex.sha1",
    remove_when = "Unverified asset index overrides in shared .minecraft roots are dropped"
)]
fn parse_unverified_minecraft_index(
    index: &AssetIndex,
    bytes: &[u8],
) -> Result<AssetIndexDocument, PrepareError> {
    AssetIndexDocument::parse(bytes).map_err(|error| index_error(index, error))
}

pub fn index_error(index: &AssetIndex, reason: impl ToString) -> PrepareError {
    PrepareError::AssetIndexUnreadable {
        id: index.id.clone(),
        reason: reason.to_string(),
    }
}

/// Counts and names file outcomes from a download pass.
pub fn summarise(outcomes: &[DownloadOutcome]) -> Prepared {
    let failures: Vec<_> = outcomes
        .iter()
        .filter_map(|outcome| {
            let reason = outcome.result.as_ref().err()?;
            Some(format!("{}: {reason}", outcome.path.display()))
        })
        .collect();
    Prepared {
        requested: outcomes.len(),
        written: outcomes.len() - failures.len(),
        failures,
    }
}

/// Downloadable files absent from the game tree.
pub fn outstanding(
    game_root: &GameDir,
    version: &Version,
    index: &AssetIndexDocument,
    target: &Target,
    staged_client: Option<&Path>,
) -> Vec<MissingFile> {
    missing_files(
        game_root,
        version,
        index,
        target,
        false,
        staged_client,
        None,
    )
}

/// Downloadable files absent from the game tree after a repair attempt.
pub fn outstanding_with_linker(
    game_root: &GameDir,
    version: &Version,
    index: &AssetIndexDocument,
    target: &Target,
    staged_client: Option<&Path>,
    linker: &ResourceLinker,
) -> Vec<MissingFile> {
    missing_files(
        game_root,
        version,
        index,
        target,
        false,
        staged_client,
        Some(linker),
    )
}

fn missing_files(
    game_root: &GameDir,
    version: &Version,
    index: &AssetIndexDocument,
    target: &Target,
    include_local: bool,
    staged_client: Option<&Path>,
    linker: Option<&ResourceLinker>,
) -> Vec<MissingFile> {
    let mut files: Vec<_> = [
        assets::client_jar(game_root, version, staged_client),
        assets::log_config(game_root, version),
    ]
    .into_iter()
    .flatten()
    .collect();
    files.extend(assets::missing_library_files(
        game_root,
        &version.libraries,
        target,
        include_local,
    ));
    files.extend(assets::missing_assets(game_root, index));
    restore_known_files(game_root, files, linker)
}

/// Readiness requires downloaded files and flat asset copies; loader callers
/// reject a version whose processor pass did not finish.
pub fn check_local_files(
    game_root: &GameDir,
    game_directory: &Path,
    version: &Version,
    target: &Target,
    linker: Option<&ResourceLinker>,
) -> Result<(), String> {
    if matches!(game_root.layout(), GameLayout::Minecraft { .. }) {
        check_minecraft_classpath(game_root, version, target)?;
    }
    let index = local_index(game_root, version.asset_index.as_ref())?;
    let missing = missing_files(game_root, version, &index, target, true, None, linker);
    if let Some(file) = missing.first() {
        return Err(format!(
            "{} required game file(s) are missing or incomplete. First: {}",
            missing.len(),
            file.path.display()
        ));
    }
    check_flat_asset_copies(game_root, game_directory, version, &index)
}

fn restore_known_files(
    game_root: &GameDir,
    files: Vec<MissingFile>,
    linker: Option<&ResourceLinker>,
) -> Vec<MissingFile> {
    let Some(linker) = linker else {
        return files;
    };
    files
        .into_iter()
        .filter(|file| {
            let Some(sha1) = file.sha1.as_deref() else {
                return true;
            };
            let tail = file.path.strip_prefix(game_root.root()).ok();
            // A repair that cannot place the entity leaves the entry in the
            // missing queue, so the caller falls back to the original download.
            match linker.restore_known(&file.path, sha1, tail) {
                Ok(restored) => !restored,
                Err(error) => {
                    tracing::warn!(
                        path = %file.path.display(),
                        %error,
                        "could not restore a shared game file"
                    );
                    true
                }
            }
        })
        .collect()
}

/// Restores flat asset copies whose hashed object is already local.
///
/// The legacy flat tree is absent from the download queue, so readiness would
/// otherwise reject a pre-1.7.3 version even with every object present.
#[axlauncher_attributes::compat(
    reason = "Minecraft 1.7.2 and older require hashed objects copied into a flat virtual or resources tree",
    remove_when = "Minecraft versions prior to 1.7.3 are dropped"
)]
pub fn restore_flat_copies(
    game_root: &GameDir,
    game_directory: &Path,
    version: &Version,
    index: &AssetIndexDocument,
) -> (usize, Vec<String>) {
    let Some(asset_index) = &version.asset_index else {
        return (0, Vec::new());
    };
    let mut restored = 0;
    let mut failures = Vec::new();
    for (destination, hash) in
        assets::missing_flat_copies(game_root, game_directory, &asset_index.id, index)
    {
        let Some(source) = game_root.asset_object(hash) else {
            continue;
        };
        if !source.is_file() {
            continue;
        }
        let result = std::fs::read(&source)
            .and_then(|bytes| axlauncher_storage::write_atomic(&destination, &bytes));
        match result {
            Ok(()) => restored += 1,
            Err(error) => failures.push(format!("{}: {error}", destination.display())),
        }
    }
    (restored, failures)
}

#[axlauncher_attributes::compat(
    reason = "Pre-1.7.3 versions fail at runtime if flat virtual or resources asset copies are missing",
    remove_when = "Minecraft versions prior to 1.7.3 are dropped"
)]
fn check_flat_asset_copies(
    game_root: &GameDir,
    game_directory: &Path,
    version: &Version,
    index: &AssetIndexDocument,
) -> Result<(), String> {
    if let Some(asset_index) = &version.asset_index
        && let Some((path, _)) =
            assets::missing_flat_copies(game_root, game_directory, &asset_index.id, index).next()
    {
        return Err(format!(
            "A required game asset is missing or incomplete: {}",
            path.display()
        ));
    }
    Ok(())
}

fn check_minecraft_classpath(
    game: &GameDir,
    version: &Version,
    target: &Target,
) -> Result<(), String> {
    let client = game.version_path(version.jar_id(), VersionPath::ClientJar);
    if !client.is_file() {
        return Err(format!("No client jar at {}.", client.display()));
    }
    if let Some(path) =
        classpath::first_missing_library(game.libraries(), &version.libraries, target)
    {
        return Err(format!("No required library at {}.", path.display()));
    }
    Ok(())
}

fn local_index(
    game_root: &GameDir,
    index: Option<&AssetIndex>,
) -> Result<AssetIndexDocument, String> {
    let Some(index) = index else {
        return Ok(AssetIndexDocument::default());
    };
    let path = game_root.asset_path(AssetPath::Index(&index.id));
    let bytes =
        std::fs::read(&path).map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    parse_local_index(game_root, index, &bytes).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/install/src/prepare.rs"]
mod tests;
