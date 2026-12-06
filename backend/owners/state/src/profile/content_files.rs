// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Component, Path, PathBuf};
use std::{fs, io};

use axlauncher_storage::{
    ContentWriterLock, DataDir, ManagedFile, ShareLinkPolicy, move_file, recycle_file,
    remove_file_permanently,
};

use super::content_journal;
use super::content_model::{
    BackupOutcome, ContentFileError, ContentFileStamp, ContentRemoval, ContentReplacement,
    RemovedContent, ReplacedContent,
};
use super::resource_directory::{ResourceDirectory, file_error, require_directory, staging_error};
use super::{ContentDestination, content_kind, folders, is_link, relative_path};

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

/// An existing content archive or the mods directory in the selected instance.
pub fn content_location(
    paths: &DataDir,
    directory: &Path,
    id: &str,
    relative: Option<&str>,
) -> Result<PathBuf, ContentFileError> {
    let directory = folders::current_directory(paths, directory, id)
        .map_err(|_| ContentFileError::InstanceChanged)?;
    let policy = ShareLinkPolicy::for_data(paths, crate::archives::portable_roots(paths));
    content_file_location(&directory, relative, &policy)
}

pub fn content_file_location(
    directory: &Path,
    relative: Option<&str>,
    policy: &ShareLinkPolicy,
) -> Result<PathBuf, ContentFileError> {
    let Some(relative) = relative else {
        return Ok(ResourceDirectory::existing(
            directory,
            ContentDestination::Mods,
            policy.clone(),
        )?
        .path()
        .to_owned());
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
    policy.verify_followable(&path)?;
    if !fs::metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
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
    policy: ShareLinkPolicy,
    _writer: ContentWriterLock,
}

impl ContentFiles {
    pub fn new(
        directory: PathBuf,
        staging: PathBuf,
        writer: ContentWriterLock,
        policy: ShareLinkPolicy,
    ) -> Self {
        Self {
            directory,
            original_staging: staging.clone(),
            staging,
            policy,
            _writer: writer,
        }
    }

    pub fn stage(&self) -> Result<ContentStage, ContentFileError> {
        self.recover_interrupted()?;
        self.ensure_staging()?;
        ContentStage::new_in(&self.staging).map_err(Into::into)
    }

    pub(super) fn ensure_staging(&self) -> Result<(), ContentFileError> {
        fs::create_dir_all(&self.staging).map_err(file_error)?;
        require_directory(&self.staging).map_err(staging_error)
    }

    pub(super) fn recover_interrupted(&self) -> io::Result<()> {
        content_journal::recover(&self.directory, &self.staging, &self.policy)
    }

    pub(super) fn directory(&self) -> &Path {
        &self.directory
    }

    pub(super) fn staging_root(&self) -> &Path {
        &self.staging
    }

    pub(super) fn policy(&self) -> ShareLinkPolicy {
        self.policy.clone()
    }

    pub(super) fn staged_path(&self, path: &Path) -> Result<PathBuf, ContentFileError> {
        staged_file(&self.original_staging, &self.staging, path)
    }

    pub fn remove(
        &self,
        relative_path: &str,
        expected: ContentFileStamp,
        removal: ContentRemoval,
    ) -> Result<RemovedContent, ContentFileError> {
        self.recover_interrupted()?;
        let mods =
            ResourceDirectory::existing(&self.directory, ContentDestination::Mods, self.policy())?;
        let (name, _) = mods.content_file(relative_path)?;
        let path = mods.file_path(name);
        mods.check_stamp(&path, expected)?;
        if self.unlink_managed(&path)? {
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
        self.recover_interrupted()?;
        let mods =
            ResourceDirectory::existing(&self.directory, ContentDestination::Mods, self.policy())?;
        let (name, state) = mods.content_file(relative_path)?;
        let source = mods.file_path(name);
        mods.check_stamp(&source, expected)?;
        if state.enabled == enabled {
            return Ok(());
        }
        let (target, _) = mods.content_file(&state.counterpart)?;
        mods.check_collision(name, target)?;
        move_file(&source, &mods.file_path(target)).map_err(file_error)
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
        self.recover_interrupted()?;
        let mods =
            ResourceDirectory::existing(&self.directory, ContentDestination::Mods, self.policy())?;
        let (old_name, old_state) = mods.content_file(request.old_relative_path)?;
        let new_path = mods.replacement_path(request.new_file_name, old_state.enabled)?;
        let (new_name, _) = mods.content_file(&new_path)?;
        let old = mods.file_path(old_name);
        mods.check_stamp(&old, request.expected)?;
        let staged = self.staged_path(request.staged)?;
        mods.check_collision(old_name, new_name)?;
        let backup = ManagedFile::ReplacedContent {
            file_name: old_name,
        }
        .path(mods.path());
        promote(&old, &staged, &mods.file_path(new_name), &backup)?;
        Ok(ReplacedContent {
            relative_path: new_path,
            backup: cleanup_backup(&backup, recycle, &self.policy),
        })
    }

    fn unlink_managed(&self, path: &Path) -> io::Result<bool> {
        if !self.policy.is_managed(path)? {
            return Ok(false);
        }
        fs::remove_file(path)?;
        Ok(true)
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
    let policy = ShareLinkPolicy::for_data(paths, crate::archives::portable_roots(paths));
    let lock = ContentWriterLock::for_profile(&directory).map_err(io::Error::from)?;
    folders::check_identity(&directory, id).map_err(|_| ContentFileError::InstanceChanged)?;
    let staging = ManagedFile::InstanceContentStaging.path(&directory);
    Ok(ContentFiles {
        directory,
        staging,
        original_staging,
        policy,
        _writer: lock,
    })
}

fn staged_file(original: &Path, root: &Path, staged: &Path) -> Result<PathBuf, ContentFileError> {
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

fn cleanup_backup(
    backup: &Path,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
    policy: &ShareLinkPolicy,
) -> BackupOutcome {
    match policy.is_managed(backup) {
        Ok(true) if remove_file_permanently(backup).is_ok() => {
            return BackupOutcome::PermanentlyDeleted;
        }
        Ok(_) => {}
        Err(error) => {
            tracing::debug!(%error, path = %backup.display(), "could not classify a managed backup");
        }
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

fn recycle_error(error: io::Error) -> ContentFileError {
    if error.kind() == io::ErrorKind::Unsupported {
        return ContentFileError::RecycleUnsupported;
    }
    file_error(error)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/state/src/profile/content_files.rs"]
mod tests;
