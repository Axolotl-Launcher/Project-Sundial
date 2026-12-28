// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop file manager and recycle bin integration.

use std::path::Path;
use std::{fs, io};

pub use axlauncher_storage_layout::portable::is_real_directory;
use axlauncher_storage_layout::portable::is_reparse_point;

#[cfg(target_os = "macos")]
mod macos;

/// How the directory was removed from its original location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderRemoval {
    Recycled,
    PermanentlyDeleted,
}

/// Opens a directory with the desktop's file manager.
pub fn open_folder(directory: &Path) -> io::Result<()> {
    open::that(directory)
}

/// Moves a directory to the recycle bin, or removes it if recycling is unsupported.
pub fn remove_folder(directory: &Path) -> io::Result<FolderRemoval> {
    finish_removal(directory, recycle(directory, true))
}

/// Recycles a directory without falling back to permanent deletion.
pub fn recycle_folder(path: &Path) -> io::Result<()> {
    if !is_real_directory(&path.symlink_metadata()?) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    recycle(path, true)
}

/// Moves a regular file to the recycle bin if the platform supports it.
pub fn recycle_file(path: &Path) -> io::Result<()> {
    recycle_regular_file(path, |path| recycle(path, false))
}

pub(super) fn regular(metadata: &fs::Metadata) -> bool {
    metadata.is_file() && !is_reparse_point(metadata)
}

pub(super) fn require_file(path: &Path) -> io::Result<()> {
    optional_file(path)?
        .then_some(())
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

pub(super) fn optional_file(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(metadata) if regular(&metadata) => Ok(true),
        Ok(_) => Err(io::ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn recycle_regular_file(
    path: &Path,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    if !regular(&fs::symlink_metadata(path)?) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    recycle(path)
}

/// Permanently unlinks a single file.
pub fn remove_file_permanently(path: &Path) -> io::Result<()> {
    fs::remove_file(path).map_err(classify_file_removal)
}

/// Renames a file within its filesystem, preserving any occupied destination.
pub fn move_file(source: &Path, destination: &Path) -> io::Result<()> {
    super::instance_folders::rename_noreplace(source, destination).map_err(classify_file_removal)
}

pub(crate) fn classify_file_removal(error: io::Error) -> io::Error {
    if cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)) {
        return io::Error::new(io::ErrorKind::ResourceBusy, error);
    }
    error
}

fn finish_removal(directory: &Path, recycling: io::Result<()>) -> io::Result<FolderRemoval> {
    match recycling {
        Ok(()) => Ok(FolderRemoval::Recycled),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => {
            std::fs::remove_dir_all(directory)?;
            Ok(FolderRemoval::PermanentlyDeleted)
        }
        Err(error) => Err(error),
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn recycle(path: &Path, _: bool) -> io::Result<()> {
    trash::delete(path).map_err(|error| recycle_error(error, path))
}

#[cfg(any(windows, target_os = "linux"))]
fn recycle_error(error: trash::Error, path: &Path) -> io::Error {
    let kind = if recycle_unavailable(&error, path) {
        io::ErrorKind::Unsupported
    } else if recycle_busy(&error) {
        io::ErrorKind::ResourceBusy
    } else {
        io::ErrorKind::Other
    };
    io::Error::new(kind, error)
}

#[cfg(windows)]
fn recycle_busy(error: &trash::Error) -> bool {
    use windows_sys::Win32::UI::Shell::COPYENGINE_E_SHARING_VIOLATION_SRC;
    matches!(
        error,
        trash::Error::Os {
            code: COPYENGINE_E_SHARING_VIOLATION_SRC,
            ..
        }
    )
}

#[cfg(target_os = "linux")]
fn recycle_busy(_: &trash::Error) -> bool {
    false
}

#[cfg(windows)]
fn recycle_unavailable(error: &trash::Error, _: &Path) -> bool {
    use windows_sys::Win32::UI::Shell::{
        COPYENGINE_E_RECYCLE_BIN_NOT_FOUND, COPYENGINE_E_RECYCLE_FORCE_NUKE,
    };

    matches!(
        error,
        trash::Error::Os {
            code: COPYENGINE_E_RECYCLE_BIN_NOT_FOUND | COPYENGINE_E_RECYCLE_FORCE_NUKE,
            ..
        }
    )
}

#[cfg(target_os = "linux")]
fn recycle_unavailable(error: &trash::Error, directory: &Path) -> bool {
    match error {
        trash::Error::FileSystem { path, source } => {
            !path.starts_with(directory)
                && matches!(
                    source.kind(),
                    io::ErrorKind::NotADirectory
                        | io::ErrorKind::ReadOnlyFilesystem
                        | io::ErrorKind::Unsupported
                )
        }
        // The Freedesktop backend has no separate error variant for a missing data home.
        trash::Error::Unknown { description } => {
            description == "Neither the XDG_DATA_HOME nor the HOME environment variable was found"
        }
        _ => false,
    }
}

#[cfg(target_os = "macos")]
use macos::recycle;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn recycle(_: &Path, _: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/storage/src/folders.rs"]
mod tests;
