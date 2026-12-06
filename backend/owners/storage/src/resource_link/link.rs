// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Link, reflink, hard-link and streaming-copy primitives.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const COPY_BUFFER: usize = 256 * 1024;
static TEMPORARY: AtomicU64 = AtomicU64::new(0);

pub(crate) fn sha1_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut digest = sha1_smol::Sha1::new();
    let mut buffer = vec![0; COPY_BUFFER];
    loop {
        let read = match file.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if read == 0 {
            return Ok(digest.digest().to_string());
        }
        digest.update(&buffer[..read]);
    }
}

pub(crate) fn sha1_matches(path: &Path, expected: &str) -> io::Result<bool> {
    if expected.len() != 40 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(false);
    }
    Ok(sha1_file(path)?.eq_ignore_ascii_case(expected))
}

/// A regular file that is not itself a link.
pub(crate) fn is_real_file(path: &Path) -> io::Result<bool> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    Ok(metadata.is_file() && !crate::resource_link::policy::is_link(&metadata))
}

pub(crate) fn create_symlink(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        Err(io::ErrorKind::Unsupported.into())
    }
}

pub(crate) fn replace_symlink(link: &Path, target: &Path) -> io::Result<()> {
    let temporary = temporary_path(link)?;
    remove_if_present(&temporary)?;
    if let Err(error) = create_symlink(target, &temporary) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    replace_path(&temporary, link)
}

pub(crate) fn reflink_atomic(source: &Path, destination: &Path) -> io::Result<()> {
    let temporary = temporary_path(destination)?;
    remove_if_present(&temporary)?;
    if let Err(error) = reflink_copy::reflink(source, &temporary) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    replace_path(&temporary, destination)
}

/// Reflinks, then proves the published bytes match `expected`.
///
/// A reflink snapshots at copy time, so a source that changed after the caller
/// verified it would otherwise publish bytes the launcher never approved.
pub(crate) fn reflink_atomic_verified(
    source: &Path,
    destination: &Path,
    expected: &str,
) -> io::Result<()> {
    reflink_atomic(source, destination)?;
    if sha1_matches(destination, expected)? {
        return Ok(());
    }
    fs::remove_file(destination)?;
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{} changed while being copied", source.display()),
    ))
}

pub(crate) fn hard_link_atomic(source: &Path, destination: &Path) -> io::Result<()> {
    let temporary = temporary_path(destination)?;
    remove_if_present(&temporary)?;
    if let Err(error) = fs::hard_link(source, &temporary) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    mark_read_only(&temporary)?;
    replace_path(&temporary, destination)
}

/// A shared entity is never written through; only the source may change it.
fn mark_read_only(path: &Path) -> io::Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(path, permissions)
}

/// Copies, then proves the staged bytes still match `expected` before publishing.
///
/// A source can change after the caller's own verification and during the copy;
/// checking the completed temporary file keeps those bytes out of `destination`.
pub(crate) fn copy_atomic_verified(
    source: &Path,
    destination: &Path,
    expected: Option<&str>,
) -> io::Result<()> {
    let temporary = temporary_path(destination)?;
    remove_if_present(&temporary)?;
    let result = copy_to(source, &temporary);
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    if let Some(expected) = expected
        && !sha1_matches(&temporary, expected)?
    {
        fs::remove_file(&temporary)?;
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} changed while being copied", source.display()),
        ));
    }
    replace_path(&temporary, destination)
}

pub(crate) fn same_volume(left: &Path, right: &Path) -> bool {
    let (Some(left), Some(right)) = (volume_key(left), volume_key(right)) else {
        return false;
    };
    left == right
}

fn copy_to(source: &Path, destination: &Path) -> io::Result<()> {
    let mut input = File::open(source)?;
    let permissions = input.metadata()?.permissions();
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let mut buffer = vec![0; COPY_BUFFER];
    loop {
        let read = match input.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
    }
    output.set_permissions(portable_permissions(permissions))?;
    output.sync_all()
}

fn portable_permissions(permissions: fs::Permissions) -> fs::Permissions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::Permissions::from_mode(permissions.mode() & 0o777)
    }
    #[cfg(not(unix))]
    {
        permissions
    }
}

fn temporary_path(destination: &Path) -> io::Result<PathBuf> {
    let parent = destination
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    fs::create_dir_all(parent)?;
    let name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("entry");
    let unique = TEMPORARY.fetch_add(1, Ordering::Relaxed);
    Ok(parent.join(format!(".axl-link-{}-{unique}-{name}", std::process::id())))
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn replace_path(temporary: &Path, destination: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        atomicwrites::replace_atomic(temporary, destination)
    }
    #[cfg(not(windows))]
    {
        fs::rename(temporary, destination)
    }
}

fn volume_key(path: &Path) -> Option<String> {
    let path = nearest_existing(path)?;
    let metadata = fs::metadata(path).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(metadata.dev().to_string())
    }
    #[cfg(windows)]
    {
        let _ = metadata;
        let absolute = std::path::absolute(path).ok()?;
        absolute
            .components()
            .next()
            .map(|component| component.as_os_str().to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = metadata;
        None
    }
}

fn nearest_existing(path: &Path) -> Option<&Path> {
    let mut current = Some(path);
    while let Some(candidate) = current {
        if candidate.exists() {
            return Some(candidate);
        }
        current = candidate.parent();
    }
    None
}
