// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Getting a version's files onto disk before a launch.
//!
//! The steps are the ones a fresh install needs: acquire the asset index if it
//! is missing, list everything absent, download and verify it, and report what
//! landed. Starting the game is a separate call, so a caller can show progress
//! between the two.

use std::path::Path;

use axlauncher_download_spi::{DEFAULT_CONCURRENCY, DownloadMode, FileDownloader, MissingFile};
use axlauncher_install::{
    assets::AssetIndexDocument,
    prepare::{
        PrepareError, Prepared, Progress, index_error, outstanding_with_linker, parse_index,
        parse_local_index, restore_flat_copies, summarise,
    },
};
use axlauncher_launch::Target;
use axlauncher_launch::version::Version;
use axlauncher_network_spi::{FetchKind, Network};
use axlauncher_storage::{AssetPath, GameDir, GameLayout, ResourceLinker};
use futures::{StreamExt, stream};

// Deferred retries can wait here while other objects fill the engine's request quota.
const ASSET_QUEUE_DEPTH: usize = 1024;

/// Ensures the asset index document exists under `game_root`.
///
/// A shared tree may already hold a modpack's index under the same ID.
pub async fn ensure_asset_index(
    network: &impl Network,
    game_root: &GameDir,
    version: &Version,
) -> Result<AssetIndexDocument, PrepareError> {
    let Some(index) = version.asset_index.clone() else {
        return Ok(AssetIndexDocument::default());
    };

    let path = game_root.asset_path(AssetPath::Index(&index.id));
    match std::fs::read(&path) {
        Ok(bytes) => return parse_local_index(game_root, &index, &bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(index_error(&index, error)),
    }
    let (document, bytes) = network
        .fetch_with(&index.url, FetchKind::Metadata, |response| {
            let bytes = response.map_err(|source| PrepareError::AssetIndex {
                id: index.id.clone(),
                source,
            })?;
            Ok((parse_index(&index, &bytes)?, bytes))
        })
        .await?;
    axlauncher_storage::write_atomic(&path, &bytes).map_err(|error| index_error(&index, error))?;
    Ok(document)
}

/// Downloads everything `version` needs that is not on disk.
pub async fn prepare(
    network: &impl Network,
    downloader: &impl FileDownloader,
    game_root: &GameDir,
    version: &Version,
    target: &Target,
    concurrency: usize,
) -> Result<Prepared, PrepareError> {
    prepare_reporting(
        network,
        downloader,
        Placement::shared(game_root),
        version,
        target,
        concurrency,
        |_| {},
    )
    .await
}

pub(crate) struct Placement<'a> {
    pub(crate) tree: &'a GameDir,
    pub(crate) directory: &'a Path,
    pub(crate) staged_client: Option<&'a Path>,
    pub(crate) linker: Option<&'a ResourceLinker>,
}

impl<'a> Placement<'a> {
    pub(crate) fn shared(tree: &'a GameDir) -> Self {
        Self {
            tree,
            directory: tree.root(),
            staged_client: None,
            linker: None,
        }
    }

    pub(crate) fn with_linker(mut self, linker: &'a ResourceLinker) -> Self {
        self.linker = Some(linker);
        self
    }
}

pub(crate) async fn prepare_reporting(
    network: &impl Network,
    downloader: &impl FileDownloader,
    placement: Placement<'_>,
    version: &Version,
    target: &Target,
    concurrency: usize,
    mut report: impl FnMut(Progress),
) -> Result<Prepared, PrepareError> {
    report(Progress::CheckingFiles);
    let index = ensure_asset_index(network, placement.tree, version).await?;
    let files = match placement.linker {
        Some(linker) => outstanding_with_linker(
            placement.tree,
            version,
            &index,
            target,
            placement.staged_client,
            linker,
        ),
        None => axlauncher_install::prepare::outstanding(
            placement.tree,
            version,
            &index,
            target,
            placement.staged_client,
        ),
    };
    let total = files.len();
    let (mut assets, files): (Vec<_>, Vec<_>) = files
        .into_iter()
        .partition(|file| file.mode == DownloadMode::MinecraftAsset);
    largest_first(&mut assets);
    if total > 0 {
        report(Progress::Downloading {
            processed: 0,
            total,
        });
    }
    let mut processed = 0;
    let asset_depth = match concurrency {
        0 | DEFAULT_CONCURRENCY => ASSET_QUEUE_DEPTH,
        limit => limit.min(ASSET_QUEUE_DEPTH),
    };
    let outcomes = stream::select(
        Box::pin(downloader.batch(&files, concurrency)),
        Box::pin(downloader.batch(&assets, asset_depth)),
    )
    .inspect(|_| {
        processed += 1;
        report(Progress::Downloading { processed, total });
    })
    .collect::<Vec<_>>()
    .await;
    report(Progress::Finishing);
    let mut prepared = summarise(&outcomes);
    if let Some(linker) = placement.linker
        && placement.staged_client.is_none()
        && matches!(placement.tree.layout(), GameLayout::Minecraft { .. })
    {
        adopt_downloaded(linker, &files, &assets, &outcomes);
    }

    // The flat tree copies from the object store, so missing copies are restored
    // after the objects land. A version whose index asks for none does nothing.
    let (restored, failures) =
        restore_flat_copies(placement.tree, placement.directory, version, &index);
    prepared.written += restored;
    prepared.failures.extend(failures);
    Ok(prepared)
}

/// Puts verified downloads outside L0 share into it, then links them back.
fn adopt_downloaded(
    linker: &ResourceLinker,
    files: &[MissingFile],
    assets: &[MissingFile],
    outcomes: &[axlauncher_download_spi::DownloadOutcome],
) {
    let hashes: std::collections::BTreeMap<_, _> = files
        .iter()
        .chain(assets)
        .filter_map(|file| Some((file.path.as_path(), file.sha1.as_deref()?)))
        .collect();
    for outcome in outcomes.iter().filter(|outcome| outcome.result.is_ok()) {
        let Some(sha1) = hashes.get(outcome.path.as_path()) else {
            continue;
        };
        match linker.adopt_shared(&outcome.path, sha1) {
            Ok(()) => {}
            Err(error) => tracing::warn!(
                path = %outcome.path.display(),
                %error,
                "could not adopt a downloaded game file into the shared store"
            ),
        }
    }
}

/// Starts the large sound files first so they do not finish after the small objects.
fn largest_first(assets: &mut [MissingFile]) {
    assets.sort_by_key(|asset| std::cmp::Reverse(asset.size));
}

#[cfg(test)]
#[path = "../../../../tests/backend/workers/installation/src/prepare.rs"]
mod tests;
