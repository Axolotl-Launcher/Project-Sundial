// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Extracted cache for the shared Lab Minecraft data bundle.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use axlauncher_lab_minecraft as minecraft;

use crate::{DataDir, DataPath, ScratchSpace, is_real_directory};

const CACHE_DIRECTORY: &str = "lab-minecraft";
const LOCK_FILE: &str = ".lock";
const STAGING_PREFIX: &str = ".staging-";
const STAGING_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const DIGEST_LENGTH: usize = 64;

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

/// Verified extraction of the embedded Minecraft data bundle, with scratch fallback.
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
    ensure_directory(&parent)?;
    let digest = minecraft::archive_digest_hex();
    let target = parent.join(digest);
    let _lock = lock_directory(&parent)?;
    let exists = target_is_real_directory(&target)?;
    if exists && minecraft::verify(&target).is_ok() {
        prune(&parent, digest);
        return Ok(target);
    }
    if exists {
        tracing::debug!("rebuilding the Lab Minecraft data cache");
        fs::remove_dir_all(&target)?;
    }
    publish(&parent, &target)?;
    prune(&parent, digest);
    Ok(target)
}

fn target_is_real_directory(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if is_real_directory(&metadata) => Ok(true),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the Lab Minecraft cache entry is not a real directory",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn lock_directory(parent: &Path) -> io::Result<fs::File> {
    let file = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(LOCK_FILE))?;
    file.lock()?;
    Ok(file)
}

fn publish(parent: &Path, target: &Path) -> io::Result<()> {
    let staging = tempfile::Builder::new()
        .prefix(STAGING_PREFIX)
        .tempdir_in(parent)?;
    minecraft::unpack_into(staging.path())?;
    let staged = staging.keep();
    match fs::rename(&staged, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            if let Err(cleanup) = fs::remove_dir_all(&staged) {
                tracing::warn!(%cleanup, "could not remove the staged Lab Minecraft bundle");
            }
            Err(error)
        }
    }
}

fn prune(parent: &Path, current: &str) {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::debug!(%error, "cannot scan the Lab Minecraft cache for obsolete entries");
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                tracing::debug!(%error, "cannot read a Lab Minecraft cache entry");
                continue;
            }
        };
        prune_entry(entry, current);
    }
}

fn prune_entry(entry: fs::DirEntry, current: &str) {
    let name = entry.file_name();
    let Some(name) = name.to_str() else {
        return;
    };
    let metadata = match fs::symlink_metadata(entry.path()) {
        Ok(metadata) => metadata,
        Err(error) => {
            tracing::debug!(%error, "cannot inspect a Lab Minecraft cache entry");
            return;
        }
    };
    if !is_real_directory(&metadata) || !obsolete_entry(name, &metadata, current) {
        return;
    }
    if let Err(error) = fs::remove_dir_all(entry.path()) {
        tracing::debug!(%error, %name, "could not remove an obsolete Lab Minecraft cache entry");
    }
}

fn obsolete_entry(name: &str, metadata: &fs::Metadata, current: &str) -> bool {
    let obsolete_digest = name.len() == DIGEST_LENGTH
        && name.bytes().all(|byte| byte.is_ascii_hexdigit())
        && name != current;
    if obsolete_digest {
        return true;
    }
    if !name.starts_with(STAGING_PREFIX) {
        return false;
    }
    metadata
        .modified()
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age > STAGING_MAX_AGE)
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
#[path = "../../../../../tests/backend/owners/storage/src/atomic_file/lab_minecraft.rs"]
mod tests;
