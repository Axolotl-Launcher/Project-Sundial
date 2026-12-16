// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Moves downloaded scratch files into the chosen folder or archive.

use std::io;
use std::path::{Path, PathBuf};

use crate::desktop::downloads::TaskStages;
use axlauncher_storage::{AtomicFile, open_for_read};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::names::{UniqueNames, file_name};
use super::{
    CatalogDownloadError, Fetched, SaveOutcome, SaveReport, SaveTarget, SavedFile, VersionFile,
};

/// Publishes the fetched files in request order; `fetched` holds one entry per file.
pub(in crate::desktop::content_catalog) fn publish(
    files: &[VersionFile],
    fetched: Vec<Fetched>,
    target: &SaveTarget,
    stages: &TaskStages,
) -> Result<SaveReport, CatalogDownloadError> {
    if stages.cancellation().is_cancelled() {
        return Err(CatalogDownloadError::Cancelled);
    }
    let fetched =
        files
            .iter()
            .zip(fetched)
            .map(|(file, fetched)| match (fetched, file_name(file)) {
                (Fetched::Ready(_), Err(error)) => Fetched::Failed(error),
                (fetched, _) => fetched,
            });
    match target {
        SaveTarget::Folder(folder) => into_folder(files, fetched, folder, stages),
        SaveTarget::Archive(path) => into_archive(files, fetched.collect(), path, stages),
    }
}

fn into_folder(
    files: &[VersionFile],
    fetched: impl Iterator<Item = Fetched>,
    folder: &Path,
    stages: &TaskStages,
) -> Result<SaveReport, CatalogDownloadError> {
    let mut names = UniqueNames::in_folder(folder).map_err(super::failed)?;
    if !stages.begin_commit() {
        return Err(CatalogDownloadError::Cancelled);
    }
    let files = files
        .iter()
        .zip(fetched)
        .map(|(file, fetched)| {
            let outcome = match fetched {
                Fetched::Ready(scratch) => match save_into(folder, file, &scratch, &mut names) {
                    Ok(path) => SaveOutcome::Saved(path),
                    Err(error) => SaveOutcome::Failed(error),
                },
                Fetched::Failed(error) => SaveOutcome::Failed(error),
                Fetched::Cancelled => SaveOutcome::Cancelled,
            };
            saved(file, outcome)
        })
        .collect();
    Ok(SaveReport {
        files,
        archive: None,
    })
}

fn save_into(
    folder: &Path,
    file: &VersionFile,
    scratch: &Path,
    names: &mut UniqueNames,
) -> Result<PathBuf, String> {
    let name = file_name(file)?;
    let chosen = names
        .claim(name, |candidate| occupied(&folder.join(candidate)))
        .ok_or_else(|| format!("No free file name is left for \"{name}\"."))?;
    let destination = folder.join(chosen);
    copy_new(scratch, &destination).map_err(|error| error.to_string())?;
    Ok(destination)
}

/// A path whose existence cannot be confirmed either way is treated as taken.
fn occupied(path: &Path) -> bool {
    path.try_exists().unwrap_or(true)
}

/// The scratch copy may sit on another volume, so the bytes are copied rather than renamed.
fn copy_new(source: &Path, destination: &Path) -> io::Result<()> {
    let mut staged = AtomicFile::new(destination)?;
    io::copy(&mut open_for_read(source)?, staged.file())?;
    staged.commit_new(destination)
}

fn into_archive(
    files: &[VersionFile],
    fetched: Vec<Fetched>,
    path: &Path,
    stages: &TaskStages,
) -> Result<SaveReport, CatalogDownloadError> {
    let ready: Option<Vec<&Path>> = fetched
        .iter()
        .map(|fetched| match fetched {
            Fetched::Ready(scratch) => Some(scratch.as_path()),
            Fetched::Failed(_) | Fetched::Cancelled => None,
        })
        .collect();
    let Some(ready) = ready else {
        return Ok(abandoned(files, fetched));
    };
    let mut names = UniqueNames::default();
    let entries = files
        .iter()
        .zip(ready)
        .map(|(file, scratch)| {
            let name = file_name(file).map_err(CatalogDownloadError::Failed)?;
            let entry = names.claim(name, |_| false).ok_or_else(|| {
                CatalogDownloadError::Failed(format!("No free entry name is left for \"{name}\"."))
            })?;
            Ok((entry, scratch))
        })
        .collect::<Result<Vec<_>, CatalogDownloadError>>()?;
    write_archive(path, &entries, stages)?;
    Ok(SaveReport {
        files: files
            .iter()
            .zip(entries)
            .map(|(file, (entry, _))| saved(file, SaveOutcome::Bundled(entry)))
            .collect(),
        archive: Some(path.to_owned()),
    })
}

fn abandoned(files: &[VersionFile], fetched: Vec<Fetched>) -> SaveReport {
    let files = files
        .iter()
        .zip(fetched)
        .map(|(file, fetched)| {
            let outcome = match fetched {
                Fetched::Ready(_) => SaveOutcome::Discarded,
                Fetched::Failed(error) => SaveOutcome::Failed(error),
                Fetched::Cancelled => SaveOutcome::Cancelled,
            };
            saved(file, outcome)
        })
        .collect();
    SaveReport {
        files,
        archive: None,
    }
}

/// Mod archives are already compressed, so entries are stored as-is.
fn write_archive(
    path: &Path,
    entries: &[(String, &Path)],
    stages: &TaskStages,
) -> Result<(), CatalogDownloadError> {
    let mut staged = AtomicFile::new(path).map_err(super::failed)?;
    let mut archive = ZipWriter::new(staged.file());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let cancellation = stages.cancellation();
    for (name, scratch) in entries {
        if cancellation.is_cancelled() {
            return Err(CatalogDownloadError::Cancelled);
        }
        archive
            .start_file(name.as_str(), options)
            .map_err(super::failed)?;
        let mut source = open_for_read(scratch).map_err(super::failed)?;
        io::copy(&mut source, &mut archive).map_err(super::failed)?;
    }
    archive.finish().map_err(super::failed)?;
    if !stages.begin_commit() {
        return Err(CatalogDownloadError::Cancelled);
    }
    staged.commit(path).map_err(super::failed)
}

fn saved(file: &VersionFile, outcome: SaveOutcome) -> SavedFile {
    SavedFile {
        name: file.name().to_owned(),
        outcome,
    }
}
