// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Extracted cache for the shared Lab Minecraft data bundle.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use axlauncher_lab_minecraft as minecraft;

use crate::{DataDir, DataPath, ScratchSpace, is_real_directory};

const CACHE_DIRECTORY: &str = "lab-minecraft";

/// An extracted Lab Minecraft bundle root that stays alive while held.
///
/// The root lives in the verified machine cache when available, otherwise in
/// a private scratch directory that is removed on drop.
pub struct LabMinecraft {
    root: PathBuf,
    _scratch: Option<tempfile::TempDir>,
}

impl LabMinecraft {
    /// The directory holding `items/`, `tags/`, `vanilla/` and the atlas files.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// Returns the verified extracted bundle, unpacking it on first use.
pub fn cached_lab_minecraft(data: &DataDir) -> io::Result<LabMinecraft> {
    match cached(data) {
        Ok(root) => Ok(LabMinecraft {
            root,
            _scratch: None,
        }),
        Err(error) => {
            tracing::warn!(
                %error,
                "Lab Minecraft data cache is unavailable; extracting to scratch"
            );
            let scratch = data.scratch(ScratchSpace::Task)?;
            minecraft::unpack_into(scratch.path())?;
            Ok(LabMinecraft {
                root: scratch.path().to_path_buf(),
                _scratch: Some(scratch),
            })
        }
    }
}

fn cached(data: &DataDir) -> io::Result<PathBuf> {
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    let target = parent.join(minecraft::archive_digest_hex());
    match fs::symlink_metadata(&target) {
        Ok(metadata) if is_real_directory(&metadata) => {
            if minecraft::verify(&target).is_ok() {
                return Ok(target);
            }
            tracing::debug!("rebuilding the Lab Minecraft data cache");
            fs::remove_dir_all(&target)?;
        }
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the Lab Minecraft cache entry is not a real directory",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    ensure_directory(&parent)?;
    let staging = tempfile::Builder::new()
        .prefix(".staging-")
        .tempdir_in(&parent)?;
    minecraft::unpack_into(staging.path())?;
    let staged = staging.keep();
    match fs::rename(&staged, &target) {
        Ok(()) => Ok(target),
        Err(error) => {
            if let Err(cleanup) = fs::remove_dir_all(&staged) {
                tracing::warn!(%cleanup, "could not remove the staged Lab Minecraft bundle");
            }
            if minecraft::verify(&target).is_ok() {
                Ok(target)
            } else {
                Err(error)
            }
        }
    }
}

fn ensure_directory(directory: &Path) -> io::Result<()> {
    match fs::symlink_metadata(directory) {
        Ok(metadata) if is_real_directory(&metadata) => Ok(()),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the Lab Minecraft cache parent is not a real directory",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir_all(directory),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/storage/src/lab_minecraft.rs"]
mod tests;
