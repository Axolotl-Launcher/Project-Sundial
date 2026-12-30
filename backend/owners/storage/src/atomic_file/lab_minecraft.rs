// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Extracted cache for the shared Lab Minecraft data bundle.

use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axlauncher_lab_minecraft as minecraft;

use crate::{DataDir, DataPath, ScratchSpace, is_real_directory};

const CACHE_DIRECTORY: &str = "lab-minecraft";
const LOCK_FILE: &str = ".lock";
const LEASE_FILE: &str = ".lease";
const STAGING_PREFIX: &str = ".staging-";
const STAGING_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_CACHED_DIGESTS: usize = 2;

/// An extracted Lab Minecraft bundle root that stays alive while held.
///
/// The root lives in the verified machine cache when available, otherwise in
/// a private scratch directory that is removed on drop. Cached roots hold a
/// shared lease so eviction skips them while a process still reads from them.
pub struct LabMinecraft {
    root: PathBuf,
    _lease: Option<fs::File>,
    _scratch: Option<tempfile::TempDir>,
}

impl LabMinecraft {
    /// The directory holding `items/`, `tags/`, `vanilla/` and the atlas files.
    // no-trace: Pure accessor for the extracted bundle root.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// Verified extraction of the embedded Minecraft data bundle, with scratch fallback.
// no-trace: On-demand cache extraction with bounded diagnostics, not a business command.
pub fn cached_lab_minecraft(data: &DataDir) -> io::Result<LabMinecraft> {
    match cached(data) {
        Ok((root, lease)) => Ok(LabMinecraft {
            root,
            _lease: Some(lease),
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
                _lease: None,
                _scratch: Some(scratch),
            })
        }
    }
}

fn cached(data: &DataDir) -> io::Result<(PathBuf, fs::File)> {
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    ensure_directory(&parent)?;
    let digest = minecraft::archive_digest_hex()?;
    let target = parent.join(digest);
    let _lock = lock_directory(&parent)?;
    let exists = target_is_real_directory(&target)?;
    if exists && minecraft::verify(&target).is_ok() {
        let lease = open_lease(&target)?;
        prune(&parent, digest);
        return Ok((target, lease));
    }
    if exists {
        tracing::debug!("rebuilding the Lab Minecraft data cache");
        fs::remove_dir_all(&target)?;
    }
    publish(&parent, &target)?;
    let lease = open_lease(&target)?;
    prune(&parent, digest);
    Ok((target, lease))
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
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(io::Error::new(
            io::ErrorKind::ResourceBusy,
            "the Lab Minecraft data cache is being updated by another process",
        )),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

fn open_lease(target: &Path) -> io::Result<fs::File> {
    let file = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(target.join(LEASE_FILE))?;
    match file.try_lock_shared() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            return Err(io::Error::new(
                io::ErrorKind::ResourceBusy,
                "the Lab Minecraft data cache is being evicted by another process",
            ));
        }
        Err(std::fs::TryLockError::Error(error)) => return Err(error),
    }
    if let Err(error) = file.set_modified(SystemTime::now()) {
        tracing::debug!(%error, "could not update the Lab Minecraft cache lease timestamp");
    }
    Ok(file)
}

fn publish(parent: &Path, target: &Path) -> io::Result<()> {
    let prefix = format!(
        "{STAGING_PREFIX}{}-",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    );
    let staging = tempfile::Builder::new()
        .prefix(&prefix)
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
    prune_stale_staging(parent);
    prune_old_digests(parent, current);
}

fn prune_stale_staging(parent: &Path) {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::debug!(%error, "cannot scan the Lab Minecraft cache for stale staging");
            return;
        }
    };
    for entry in entries.flatten() {
        remove_if_stale_staging(&entry);
    }
}

fn remove_if_stale_staging(entry: &fs::DirEntry) {
    let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
        return;
    };
    if !name.starts_with(STAGING_PREFIX) {
        return;
    }
    let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
        return;
    };
    if !is_real_directory(&metadata) {
        return;
    }
    if !staging_age_seconds(&name).is_some_and(|age| age > STAGING_MAX_AGE.as_secs()) {
        return;
    }
    if let Err(error) = fs::remove_dir_all(entry.path()) {
        tracing::debug!(%error, %name, "could not remove a stale Lab Minecraft staging directory");
    }
}

fn staging_age_seconds(name: &str) -> Option<u64> {
    let timestamp = name.strip_prefix(STAGING_PREFIX)?.split('-').next()?;
    let created = timestamp.parse::<u64>().ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(now.saturating_sub(created))
}

/// Keeps the current digest and the most recently used older digests up to
/// `MAX_CACHED_DIGESTS`. Older directories are removed only when no running
/// launcher holds their shared lease, so lazy reads stay valid.
fn prune_old_digests(parent: &Path, current: &str) {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::debug!(%error, "cannot scan the Lab Minecraft cache for old bundles");
            return;
        }
    };
    let mut candidates: Vec<(SystemTime, PathBuf, String)> = Vec::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_digest_name(&name) || name == current {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !is_real_directory(&metadata) {
            continue;
        }
        let used = fs::metadata(path.join(LEASE_FILE))
            .and_then(|metadata| metadata.modified())
            .or_else(|_| metadata.modified())
            .unwrap_or(UNIX_EPOCH);
        candidates.push((used, path, name));
    }
    candidates.sort_by_key(|left| Reverse(left.0));
    let keep = MAX_CACHED_DIGESTS.saturating_sub(1);
    for (_, path, name) in candidates.into_iter().skip(keep) {
        if remove_unleased_digest(&path) {
            tracing::debug!(%name, "removed an old Lab Minecraft cache directory");
        }
    }
}

fn is_digest_name(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn remove_unleased_digest(path: &Path) -> bool {
    let lease = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.join(LEASE_FILE));
    let Ok(lease) = lease else {
        return false;
    };
    match lease.try_lock() {
        Ok(()) => {
            drop(lease);
            fs::remove_dir_all(path).is_ok()
        }
        Err(_) => false,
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
#[path = "../../../../../tests/backend/owners/storage/src/atomic_file/lab_minecraft.rs"]
mod tests;
