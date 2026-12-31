// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use axlauncher_download_spi::{DownloadFailure, FileDownloader};
use axlauncher_instance_content::operations::DownloadSource;
use axlauncher_storage::ScratchSpace;
use futures::{StreamExt, stream};

use super::super::data::DataRoot;
use super::super::downloads::{DownloadCenter, DownloadTaskKind, StageKind, TaskOutcome};
use super::{CatalogDownloadError, VersionFile};

mod names;
mod output;

const FILE_CONCURRENCY: usize = 4;

#[derive(Clone, Debug)]
pub enum SaveTarget {
    Folder(PathBuf),
    Archive(PathBuf),
}

#[non_exhaustive]
#[derive(Debug)]
pub struct SaveReport {
    pub files: Vec<SavedFile>,
    pub archive: Option<PathBuf>,
}

impl SaveReport {
    pub fn is_complete(&self) -> bool {
        self.unsaved().next().is_none()
    }

    pub fn unsaved(&self) -> impl Iterator<Item = &SavedFile> {
        self.files.iter().filter(|file| {
            !matches!(
                file.outcome,
                SaveOutcome::Saved(_) | SaveOutcome::Bundled(_)
            )
        })
    }
}

#[non_exhaustive]
#[derive(Debug)]
pub struct SavedFile {
    pub name: String,
    pub outcome: SaveOutcome,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved(PathBuf),
    Bundled(String),
    Discarded,
    Failed(String),
    Cancelled,
}

pub fn save_files(
    center: &DownloadCenter,
    paths: &DataRoot,
    label: &str,
    files: &[VersionFile],
    target: &SaveTarget,
) -> Result<SaveReport, CatalogDownloadError> {
    if files.is_empty() {
        return Err(CatalogDownloadError::Failed(
            "No files were selected.".into(),
        ));
    }
    let scratch = paths.0.scratch(ScratchSpace::Task).map_err(failed)?;
    let owner = center
        .begin(
            DownloadTaskKind::CatalogFile,
            label,
            &[StageKind::ContentFiles],
        )
        .map_err(failed)?;
    let stages = owner.stages();
    let stage = stages.stage(StageKind::ContentFiles);
    stage.start();
    stage.set_expected(files.len(), files.iter().map(VersionFile::size).sum());
    let cancellation = owner.cancellation();
    let fetched = center
        .runtime()
        .drive_owner_work(fetch(files, scratch.path(), |source| {
            stage
                .pack_downloader(source.origins)
                .with_cancellation(cancellation.clone())
        }));
    let report = output::publish(files, fetched, target, &stages);
    let outcome = task_outcome(&report);
    stage.settle(outcome == TaskOutcome::Completed);
    owner.finish(outcome);
    report
}

fn failed(error: impl ToString) -> CatalogDownloadError {
    CatalogDownloadError::Failed(error.to_string())
}

fn task_outcome(report: &Result<SaveReport, CatalogDownloadError>) -> TaskOutcome {
    match report {
        Ok(report) if report.is_complete() => TaskOutcome::Completed,
        Ok(report)
            if report
                .files
                .iter()
                .any(|file| file.outcome == SaveOutcome::Cancelled) =>
        {
            TaskOutcome::Cancelled
        }
        Err(CatalogDownloadError::Cancelled) => TaskOutcome::Cancelled,
        Ok(_) | Err(CatalogDownloadError::Failed(_)) => TaskOutcome::Failed,
    }
}

pub(super) enum Fetched {
    Ready(PathBuf),
    Failed(String),
    Cancelled,
}

pub(super) async fn fetch<D: FileDownloader>(
    files: &[VersionFile],
    scratch: &Path,
    downloader: impl Fn(&DownloadSource) -> D,
) -> Vec<Fetched> {
    let downloader = &downloader;
    stream::iter(files.iter().enumerate())
        .map(|(index, file)| async move {
            let destination = scratch.join(index.to_string());
            fetch_one(file, destination, downloader).await
        })
        .buffered(FILE_CONCURRENCY)
        .collect()
        .await
}

async fn fetch_one<D: FileDownloader>(
    file: &VersionFile,
    destination: PathBuf,
    downloader: &impl Fn(&DownloadSource) -> D,
) -> Fetched {
    if let Err(error) = names::file_name(file) {
        return Fetched::Failed(error);
    }
    let Some(source) = file.source() else {
        return Fetched::Failed("No direct download is available for this file.".into());
    };
    match source
        .download_for(
            &downloader(source),
            &destination,
            axlauncher_download_spi::DownloadPurpose::ContentFile { batch: true },
        )
        .await
    {
        Ok(()) => Fetched::Ready(destination),
        Err(DownloadFailure::Cancelled) => Fetched::Cancelled,
        Err(error) => Fetched::Failed(error.to_string()),
    }
}

pub fn suggested_archive_name(label: &str) -> Option<String> {
    let name = format!("{label}.zip");
    axlauncher_domain::is_portable_directory_name(&name).then_some(name)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/content_catalog/bundle.rs"]
pub(super) mod tests;
