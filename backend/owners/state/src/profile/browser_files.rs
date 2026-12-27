// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::ContentFiles;
use axlauncher_storage::{
    AtomicFile, DiagnosticDirectory, DirectoryDocument, GameDir, ManagedFile, copy_instance_folder,
    move_instance_folder, recycle_file, recycle_folder,
};
use std::time::SystemTime;
use std::{
    io,
    path::{Component, Path},
};

#[derive(Clone, Copy)]
pub enum BrowserEdit<'a> {
    CopyTo(&'a Path),
    Recycle(&'a GameDir),
}

impl ContentFiles {
    pub fn check_browser_edit(&self, relative: &Path, edit: BrowserEdit<'_>) -> io::Result<()> {
        if relative.as_os_str().is_empty()
            || !relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let BrowserEdit::Recycle(game) = edit else {
            return Ok(());
        };
        let root = self.directory();
        let source = root.join(relative);
        let shared = [game.versions(), game.libraries(), game.assets()];
        if protected(root, relative)
            || (game.root() == root && shared.iter().any(|dir| source.starts_with(dir)))
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    /// Recheck the selected entry under the current instance's writer before changing it.
    pub fn edit_browser_entry(
        &self,
        relative: &Path,
        size: Option<u64>,
        modified: SystemTime,
        edit: BrowserEdit<'_>,
    ) -> io::Result<()> {
        self.check_browser_edit(relative, edit)?;
        let root = self.directory();
        let source = root.join(relative);
        let parent = relative.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let name = relative.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let directory = DiagnosticDirectory::open(root)?.directory(parent)?;
        let file = checked_file(&directory, &source, size, modified)?;
        if let BrowserEdit::CopyTo(destination) = edit {
            let folder = destination.canonicalize()?;
            return copy_entry(&source, file, &folder, &folder.join(name));
        }
        if file.is_some() {
            drop(file);
            recycle_file(&source)
        } else {
            recycle_folder(&source)
        }
    }
}

fn protected(root: &Path, relative: &Path) -> bool {
    let Some(first) = relative.iter().next() else {
        return true;
    };
    let profile = DirectoryDocument::Profile.path(root);
    profile
        .file_name()
        .is_some_and(|name| first.eq_ignore_ascii_case(name))
        || [
            ManagedFile::InstanceContentCache,
            ManagedFile::InstanceContentStaging,
            ManagedFile::InstancePackLock,
            ManagedFile::InstancePackBackup,
            ManagedFile::InstanceRuntime,
            ManagedFile::MinecraftPrivate,
        ]
        .into_iter()
        .any(|path| first.eq_ignore_ascii_case(path.relative_path().as_os_str()))
}

fn checked_file(
    directory: &DiagnosticDirectory,
    source: &Path,
    size: Option<u64>,
    modified: SystemTime,
) -> io::Result<Option<std::fs::File>> {
    let name = Path::new(source.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    let Some(bytes) = size else {
        let _pinned = directory.directory(name)?;
        if source.symlink_metadata()?.modified()? != modified {
            return Err(io::ErrorKind::InvalidData.into());
        }
        return Ok(None);
    };
    let file = directory.file(name)?;
    let metadata = file.metadata()?;
    if metadata.len() != bytes || metadata.modified()? != modified {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(file))
}

fn copy_entry(
    source: &Path,
    file: Option<std::fs::File>,
    folder: &Path,
    target: &Path,
) -> io::Result<()> {
    if let Some(mut file) = file {
        let mut staged = AtomicFile::new(target)?;
        io::copy(&mut file, staged.file())?;
        return staged.commit_new(target);
    }
    if folder.starts_with(source.canonicalize()?) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let stage = tempfile::tempdir_in(folder)?;
    copy_instance_folder(source, stage.path(), &[])?;
    move_instance_folder(stage.path(), target)
}
