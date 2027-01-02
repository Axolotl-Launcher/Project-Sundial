// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{fs, io, path::Path};

use crate::{DataDir, Document, FileLock, folders::optional_file};

// no-trace: The Lab history operation owns the writer lock and first-use file relocation.
pub fn lock_history(data: &DataDir, document: Document) -> io::Result<fs::File> {
    if !matches!(
        document,
        Document::SeedMap
            | Document::Schematics
            | Document::BannerDesigner
            | Document::RecipeGenerator
    ) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = data.document(document);
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    ensure_directory(directory)?;
    let guard = data.lock_document(document)?;
    if !optional_file(&path)? {
        adopt_history(data, &path)?;
    }
    Ok(guard)
}

pub(super) fn ensure_directory(directory: &Path) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    if !crate::is_real_directory(&directory.symlink_metadata()?) {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(())
}

fn adopt_history(data: &DataDir, destination: &Path) -> io::Result<()> {
    let name = destination.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let source = data.document(Document::Settings).with_file_name(name);
    if !optional_file(&source)? {
        return Ok(());
    }
    let directory = source.parent().ok_or(io::ErrorKind::InvalidInput)?;
    if !crate::is_real_directory(&directory.symlink_metadata()?) {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    let _guard = FileLock::exclusive(&source.with_extension("lock"))?;
    move_record(&source, destination)
}

pub(super) fn move_record(source: &Path, destination: &Path) -> io::Result<()> {
    if optional_file(source)? {
        crate::instance_folders::rename_noreplace(source, destination)?;
        crate::atomic_file::sync_parent(destination)?;
        crate::atomic_file::sync_parent(source)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/atomic_file/records.rs"]
mod tests;
