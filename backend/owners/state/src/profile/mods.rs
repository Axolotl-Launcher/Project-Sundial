// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The mods folder's filename rules and the staging promotion primitives.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use axlauncher_domain::is_portable_directory_name;
use axlauncher_storage::{ManagedFile, ResourceLinker, move_file, remove_file_permanently};

use super::content_files::BackupOutcome;
use super::{
    ContentFileError, ContentFileStamp, ResourceKind, ToggleState, is_link, relative_path,
    toggle_state,
};

pub(crate) struct ModsDirectory {
    pub(crate) path: PathBuf,
}

impl ModsDirectory {
    pub(super) fn new(directory: &Path) -> Result<Self, ContentFileError> {
        let path = ManagedFile::InstanceMods.path(directory);
        require_directory(&path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => ContentFileError::Changed,
            io::ErrorKind::InvalidInput => ContentFileError::InvalidPath,
            _ => error.into(),
        })?;
        Ok(Self { path })
    }

    fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("managed mods directory name")
    }

    pub(super) fn file_path(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    pub(super) fn mod_file<'a>(
        &self,
        path: &'a str,
    ) -> Result<(&'a str, ToggleState), ContentFileError> {
        let (folder, leaf) = path.split_once('/').ok_or(ContentFileError::InvalidPath)?;
        if folder != self.name() || leaf.contains('/') || !relative_path(path) {
            return Err(ContentFileError::InvalidPath);
        }
        let state = toggle_state(ResourceKind::Mod, path).ok_or(ContentFileError::InvalidPath)?;
        Ok((leaf, state))
    }

    pub(super) fn replacement_path(
        &self,
        name: &str,
        enabled: bool,
    ) -> Result<String, ContentFileError> {
        if !is_enabled_mod_filename(name) {
            return Err(ContentFileError::InvalidPath);
        }
        let path = format!("{}/{name}", self.name());
        let (_, state) = self.mod_file(&path)?;
        Ok(if enabled { path } else { state.counterpart })
    }

    pub(super) fn check_collision(&self, old: &str, target: &str) -> Result<(), ContentFileError> {
        let collision = fs::read_dir(&self.path)?.try_fold(false, |found, entry| {
            let name = entry?.file_name();
            Ok::<_, io::Error>(found || (name != old && name.eq_ignore_ascii_case(target)))
        })?;
        if collision {
            return Err(ContentFileError::TargetExists);
        }
        Ok(())
    }

    pub(super) fn toggle(&self, name: &str, state: ToggleState) -> Result<(), ContentFileError> {
        let (target, _) = self.mod_file(&state.counterpart)?;
        self.check_collision(name, target)?;
        move_file(&self.file_path(name), &self.file_path(target)).map_err(file_error)
    }
}

/// A replacement must be a portable filename for an enabled mod archive.
pub fn is_enabled_mod_filename(name: &str) -> bool {
    is_portable_directory_name(name)
        && toggle_state(ResourceKind::Mod, name).is_some_and(|state| state.enabled)
}

pub(super) fn check_stamp(
    path: &Path,
    expected: ContentFileStamp,
    linker: &ResourceLinker,
) -> Result<(), ContentFileError> {
    let metadata = linker.metadata(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => ContentFileError::Changed,
        _ => file_error(error),
    })?;
    let Some(metadata) = metadata.filter(|metadata| metadata.is_file()) else {
        return Err(ContentFileError::Changed);
    };
    if metadata.len() != expected.size || metadata.modified().ok() != Some(expected.modified) {
        return Err(ContentFileError::Changed);
    }
    Ok(())
}

pub(super) fn require_directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || is_link(&metadata) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

pub(super) fn staged_file(
    original: &Path,
    root: &Path,
    staged: &Path,
) -> Result<PathBuf, ContentFileError> {
    let relative = staged
        .strip_prefix(root)
        .or_else(|_| staged.strip_prefix(original))
        .map_err(|_| ContentFileError::InvalidPath)?;
    let mut components = relative.components();
    let (Some(Component::Normal(job)), Some(Component::Normal(name)), None) =
        (components.next(), components.next(), components.next())
    else {
        return Err(ContentFileError::InvalidPath);
    };
    let job = root.join(job);
    require_directory(root)
        .and_then(|()| require_directory(&job))
        .map_err(staging_error)?;
    let path = job.join(name);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if !metadata.is_file() || is_link(&metadata) => {
            Err(ContentFileError::InvalidPath)
        }
        Ok(_) => Ok(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(path),
        Err(error) => Err(file_error(error)),
    }
}

pub(super) fn staging_error(error: io::Error) -> ContentFileError {
    if error.kind() == io::ErrorKind::InvalidInput {
        return ContentFileError::InvalidPath;
    }
    file_error(error)
}

pub(super) fn promote(
    old: &Path,
    staged: &Path,
    target: &Path,
    backup: &Path,
) -> Result<(), ContentFileError> {
    move_file(old, backup).map_err(file_error)?;
    let Err(error) = move_file(staged, target) else {
        return Ok(());
    };
    if let Err(restore) = move_file(backup, old) {
        return Err(io::Error::other(format!(
            "{error}. The previous version is still at {} because restoring it failed: {restore}",
            backup.display(),
        ))
        .into());
    }
    Err(file_error(error))
}

pub(super) fn cleanup_backup(
    backup: &Path,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
    linker: &ResourceLinker,
) -> BackupOutcome {
    if linker.unlink_managed(backup).unwrap_or(false) {
        return BackupOutcome::PermanentlyDeleted;
    }
    match recycle(backup) {
        Ok(()) => BackupOutcome::Recycled,
        Err(error)
            if error.kind() == io::ErrorKind::Unsupported
                && remove_file_permanently(backup).is_ok() =>
        {
            BackupOutcome::PermanentlyDeleted
        }
        Err(_) => BackupOutcome::Kept {
            file_name: backup
                .file_name()
                .expect("backup file name")
                .to_string_lossy()
                .into_owned(),
        },
    }
}

pub(super) fn recycle_error(error: io::Error) -> ContentFileError {
    if error.kind() == io::ErrorKind::Unsupported {
        return ContentFileError::RecycleUnsupported;
    }
    file_error(error)
}

pub(super) fn file_error(error: io::Error) -> ContentFileError {
    match error.kind() {
        io::ErrorKind::ResourceBusy => ContentFileError::InUse,
        io::ErrorKind::AlreadyExists => ContentFileError::TargetExists,
        _ => error.into(),
    }
}
