// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

use axlauncher_download_spi::{DEFAULT_CONCURRENCY, DownloadPurpose, FileDownloader, MissingFile};
use axlauncher_install::{
    assets::{AssetIndexDocument, materialise_flat},
    prepare::{
        PrepareError, Prepared, Progress, index_error, outstanding, parse_index, parse_local_index,
        summarise,
    },
};
use axlauncher_launch::Target;
use axlauncher_launch::version::Version;
use axlauncher_network_spi::{FetchKind, Network};
use axlauncher_storage::{AssetPath, GameDir};
use futures::{StreamExt, stream};

const ASSET_QUEUE_DEPTH: usize = 1024;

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
}

impl<'a> Placement<'a> {
    pub(crate) fn shared(tree: &'a GameDir) -> Self {
        Self {
            tree,
            directory: tree.root(),
            staged_client: None,
        }
    }
}

// no-trace: preparation work under the enclosing install operation span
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
    let files = outstanding(
        placement.tree,
        version,
        &index,
        target,
        placement.staged_client,
    );
    let total = files.len();
    let (mut assets, files): (Vec<_>, Vec<_>) = files
        .into_iter()
        .partition(|file| file.purpose == DownloadPurpose::GameAsset);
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

    if let Some(index_id) = version.asset_index.as_ref().map(|index| index.id.as_str()) {
        prepared.failures.extend(materialise_flat(
            placement.tree,
            placement.directory,
            index_id,
            &index,
        ));
    }
    Ok(prepared)
}

fn largest_first(assets: &mut [MissingFile]) {
    assets.sort_by_key(|asset| std::cmp::Reverse(asset.size));
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/installation/install_runtime/src/prepare.rs"]
mod tests;
