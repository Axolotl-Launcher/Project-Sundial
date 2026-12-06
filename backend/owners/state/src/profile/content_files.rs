// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{fs, io};

use axlauncher_storage::{
    ContentWriterLock, DataDir, ManagedFile, ResourceLinker, move_file, recycle_file,
    remove_file_permanently,
};

use super::mods::{
    ModsDirectory, check_stamp, cleanup_backup, file_error, promote, recycle_error,
    require_directory, staged_file, staging_error,
};
use super::{content_kind, folders, relative_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentFileStamp {
    pub size: u64,
    pub modified: SystemTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentRemoval {
    Recycle,
    Permanent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovedContent {
    Recycled,
    PermanentlyDeleted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupOutcome {
    Recycled,
    PermanentlyDeleted,
    Kept { file_name: String },
}

pub struct ContentReplacement<'a> {
    pub old_relative_path: &'a str,
    pub expected: ContentFileStamp,
    pub staged: &'a Path,
    pub new_file_name: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacedContent {
    pub relative_path: String,
    pub backup: BackupOutcome,
}

/// A same-filesystem work directory for one replacement download.
pub struct ContentStage(tempfile::TempDir);

impl ContentStage {
    pub(super) fn new_in(directory: &Path) -> io::Result<Self> {
        tempfile::tempdir_in(directory).map(Self)
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

/// Reserves an operation directory under the current instance's staging root.
pub fn stage_content(
    paths: &DataDir,
    directory: &Path,
    id: &str,
) -> Result<ContentStage, ContentFileError> {
    lock_content_files(paths, directory, id)?.stage()
}

#[derive(Debug, thiserror::Error)]
pub enum ContentFileError {
    #[error("the selected instance has changed")]
    InstanceChanged,
    #[error("invalid instance content path")]
    InvalidPath,
    #[error("the selected file has changed")]
    Changed,
    #[error("the file is in use")]
    InUse,
    #[error("the destination already exists")]
    TargetExists,
    #[error("the recycle bin is unavailable")]
    RecycleUnsupported,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// An existing content archive or the mods directory in the selected instance.
pub fn content_location(
    paths: &DataDir,
    directory: &Path,
    id: &str,
    relative: Option<&str>,
) -> Result<PathBuf, ContentFileError> {
    let directory = folders::current_directory(paths, directory, id)
        .map_err(|_| ContentFileError::InstanceChanged)?;
    content_file_location(&directory, relative, &ResourceLinker::from_data_dir(paths)?)
}

pub fn content_file_location(
    directory: &Path,
    relative: Option<&str>,
    linker: &ResourceLinker,
) -> Result<PathBuf, ContentFileError> {
    let Some(relative) = relative else {
        return Ok(ModsDirectory::new(directory)?.path);
    };
    let (parent, name) = relative
        .rsplit_once('/')
        .filter(|_| relative_path(relative) && content_kind(relative).is_some())
        .ok_or(ContentFileError::InvalidPath)?;
    let mut path = directory.to_path_buf();
    for part in parent.split('/') {
        path.push(part);
        require_directory(&path)?;
    }
    path.push(name);
    let metadata = linker.metadata(&path)?;
    if !metadata.is_some_and(|metadata| metadata.is_file()) {
        return Err(ContentFileError::InvalidPath);
    }
    Ok(path)
}

/// Removes one unchanged mod under the selected profile's writer lock.
pub fn remove_content(
    paths: &DataDir,
    directory: &Path,
    id: &str,
    relative_path: &str,
    expected: ContentFileStamp,
    removal: ContentRemoval,
) -> Result<RemovedContent, ContentFileError> {
    lock_content_files(paths, directory, id)?.remove(relative_path, expected, removal)
}

/// Mutations in the current physical game directory under its writer lock.
pub struct ContentFiles {
    directory: PathBuf,
    staging: PathBuf,
    original_staging: PathBuf,
    linker: ResourceLinker,
    _writer: ContentWriterLock,
}

impl ContentFiles {
    pub fn new(
        directory: PathBuf,
        staging: PathBuf,
        writer: ContentWriterLock,
        linker: ResourceLinker,
    ) -> Self {
        Self {
            directory,
            original_staging: staging.clone(),
            staging,
            linker,
            _writer: writer,
        }
    }

    pub fn stage(&self) -> Result<ContentStage, ContentFileError> {
        let root = &self.staging;
        fs::create_dir_all(root).map_err(file_error)?;
        require_directory(root).map_err(staging_error)?;
        Ok(ContentStage(tempfile::tempdir_in(root)?))
    }

    pub fn remove(
        &self,
        relative_path: &str,
        expected: ContentFileStamp,
        removal: ContentRemoval,
    ) -> Result<RemovedContent, ContentFileError> {
        let mods = ModsDirectory::new(&self.directory)?;
        let (name, _) = mods.mod_file(relative_path)?;
        let path = mods.path.join(name);
        check_stamp(&path, expected, &self.linker)?;
        if self.linker.unlink_managed(&path)? {
            return Ok(RemovedContent::PermanentlyDeleted);
        }
        match removal {
            ContentRemoval::Recycle => recycle_file(&path)
                .map(|()| RemovedContent::Recycled)
                .map_err(recycle_error),
            ContentRemoval::Permanent => remove_file_permanently(&path)
                .map(|()| RemovedContent::PermanentlyDeleted)
                .map_err(file_error),
        }
    }

    pub fn set_enabled(
        &self,
        relative_path: &str,
        expected: ContentFileStamp,
        enabled: bool,
    ) -> Result<(), ContentFileError> {
        let mods = ModsDirectory::new(&self.directory)?;
        let (name, state) = mods.mod_file(relative_path)?;
        let source = mods.path.join(name);
        check_stamp(&source, expected, &self.linker)?;
        if state.enabled == enabled {
            return Ok(());
        }
        let (target, _) = mods.mod_file(&state.counterpart)?;
        mods.check_collision(name, target)?;
        move_file(&source, &mods.path.join(target)).map_err(file_error)
    }

    pub fn replace(
        &self,
        request: ContentReplacement<'_>,
    ) -> Result<ReplacedContent, ContentFileError> {
        self.replace_with(request, recycle_file)
    }

    fn replace_with(
        &self,
        request: ContentReplacement<'_>,
        recycle: impl FnOnce(&Path) -> io::Result<()>,
    ) -> Result<ReplacedContent, ContentFileError> {
        let mods = ModsDirectory::new(&self.directory)?;
        let (old_name, old_state) = mods.mod_file(request.old_relative_path)?;
        let new_path = mods.replacement_path(request.new_file_name, old_state.enabled)?;
        let (new_name, _) = mods.mod_file(&new_path)?;
        let old = mods.path.join(old_name);
        check_stamp(&old, request.expected, &self.linker)?;
        let staged = staged_file(&self.original_staging, &self.staging, request.staged)?;
        mods.check_collision(old_name, new_name)?;
        let backup = ManagedFile::ReplacedContent {
            file_name: old_name,
        }
        .path(&mods.path);
        promote(&old, &staged, &mods.path.join(new_name), &backup)?;
        Ok(ReplacedContent {
            relative_path: new_path,
            backup: cleanup_backup(&backup, recycle, &self.linker),
        })
    }
}

/// Applies the requested enabled state by renaming an unchanged mod in place.
pub fn set_content_enabled(
    paths: &DataDir,
    directory: &Path,
    id: &str,
    relative_path: &str,
    expected: ContentFileStamp,
    enabled: bool,
) -> Result<(), ContentFileError> {
    lock_content_files(paths, directory, id)?.set_enabled(relative_path, expected, enabled)
}

/// Publishes a verified staged file and recycles the previous version.
pub fn replace_content(
    paths: &DataDir,
    directory: &Path,
    id: &str,
    request: ContentReplacement<'_>,
) -> Result<ReplacedContent, ContentFileError> {
    lock_content_files(paths, directory, id)?.replace(request)
}

#[cfg(test)]
fn replace_with(
    paths: &DataDir,
    original_directory: &Path,
    id: &str,
    request: ContentReplacement<'_>,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<ReplacedContent, ContentFileError> {
    lock_content_files(paths, original_directory, id)?.replace_with(request, recycle)
}

pub fn lock_content_files(
    paths: &DataDir,
    directory: &Path,
    id: &str,
) -> Result<ContentFiles, ContentFileError> {
    let original_staging = ManagedFile::InstanceContentStaging.path(directory);
    let directory = folders::current_directory(paths, directory, id)
        .map_err(|_| ContentFileError::InstanceChanged)?;
    let linker = ResourceLinker::from_data_dir(paths)?;
    let lock = ContentWriterLock::for_profile(&directory).map_err(io::Error::from)?;
    folders::check_identity(&directory, id).map_err(|_| ContentFileError::InstanceChanged)?;
    let staging = ManagedFile::InstanceContentStaging.path(&directory);
    Ok(ContentFiles {
        directory,
        staging,
        original_staging,
        linker,
        _writer: lock,
    })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/state/src/profile/content_files.rs"]
mod tests;
