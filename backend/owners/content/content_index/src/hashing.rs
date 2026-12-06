// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::{self, File};
use std::io::{self, Read, Seek};
use std::path::Path;
use std::time::SystemTime;

use axlauncher_mod_metadata::{FileDigest, Fingerprint, fingerprint_length};
use axlauncher_storage::ShareLinkPolicy;

use crate::Sha1;

const CHUNK_SIZE: usize = 256 * 1024;

/// The managed-link policy a caller applies before following a path.
///
/// Content crates hold this without naming the storage type, and hashing
/// re-checks it immediately before every read.
#[derive(Debug, Clone)]
pub struct FollowPolicy(ShareLinkPolicy);

impl FollowPolicy {
    pub fn new(policy: ShareLinkPolicy) -> Self {
        Self(policy)
    }

    fn verify(&self, path: &Path) -> io::Result<()> {
        self.0.verify_followable(path)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HashError {
    #[error("file hashing was canceled")]
    Canceled,
    #[error("the file changed repeatedly during hashing")]
    Unstable,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// A digest and metadata taken from a stable read of one file.
#[derive(Debug, PartialEq, Eq)]
pub struct HashedFile {
    pub sha1: Sha1,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub filtered_length: u64,
}

/// SHA-1 and both byte counts from a stable, cancellable read.
pub fn hash_file(path: &Path, canceled: impl Fn() -> bool) -> Result<HashedFile, HashError> {
    hash_file_with_policy(path, None, canceled)
}

/// SHA-1 and both byte counts, refusing to follow a link `policy` does not own.
pub fn hash_file_with_policy(
    path: &Path,
    policy: Option<&FollowPolicy>,
    canceled: impl Fn() -> bool,
) -> Result<HashedFile, HashError> {
    stable_read(path, policy, &canceled, |file, buffer, stat, _| {
        let mut digest = FileDigest::default();
        let size = stream(file, buffer, &canceled, |chunk| digest.update(chunk))?;
        let digest = digest.finish();
        Ok((size == stat.size).then(|| HashedFile {
            sha1: digest
                .sha1
                .parse()
                .expect("SHA-1 produces 40 hexadecimal digits"),
            size,
            modified: stat.modified,
            filtered_length: digest.filtered_length,
        }))
    })
}

/// CurseForge's fingerprint, with a length pass only when needed.
pub fn fingerprint_file(
    path: &Path,
    filtered_length: Option<u64>,
    canceled: impl Fn() -> bool,
) -> Result<u32, HashError> {
    fingerprint_file_with_policy(path, filtered_length, None, canceled)
}

/// CurseForge's fingerprint, refusing to follow a link `policy` does not own.
pub fn fingerprint_file_with_policy(
    path: &Path,
    filtered_length: Option<u64>,
    policy: Option<&FollowPolicy>,
    canceled: impl Fn() -> bool,
) -> Result<u32, HashError> {
    stable_read(path, policy, &canceled, |file, buffer, stat, retry| {
        let length = match filtered_length.filter(|_| !retry) {
            Some(length) => Some(length),
            None => measure_fingerprint(file, buffer, &canceled, stat.size)?,
        };
        let Some(filtered_length) = length else {
            return Ok(None);
        };
        let mut fingerprint = Fingerprint::new(filtered_length);
        let mut actual_length = 0;
        let size = stream(file, buffer, &canceled, |chunk| {
            fingerprint.update(chunk);
            actual_length += fingerprint_length(chunk);
        })?;
        Ok((size == stat.size && actual_length == filtered_length).then(|| fingerprint.finish()))
    })
}

fn measure_fingerprint(
    file: &mut File,
    buffer: &mut [u8],
    canceled: &impl Fn() -> bool,
    expected_size: u64,
) -> Result<Option<u64>, HashError> {
    let mut length = 0;
    let size = stream(file, buffer, canceled, |chunk| {
        length += fingerprint_length(chunk)
    })?;
    if size != expected_size {
        return Ok(None);
    }
    file.rewind()?;
    Ok(Some(length))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stat {
    size: u64,
    modified: Option<SystemTime>,
}

impl Stat {
    fn from_metadata(metadata: fs::Metadata) -> io::Result<Self> {
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "expected a regular content file",
            ));
        }
        Ok(Self {
            size: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }
}

fn stable_read<T>(
    path: &Path,
    policy: Option<&FollowPolicy>,
    canceled: &impl Fn() -> bool,
    mut read: impl FnMut(&mut File, &mut [u8], Stat, bool) -> Result<Option<T>, HashError>,
) -> Result<T, HashError> {
    check_canceled(canceled)?;
    let mut buffer = vec![0; CHUNK_SIZE];
    for retry in [false, true] {
        check_canceled(canceled)?;
        if let Some(policy) = policy {
            policy.verify(path)?;
        }
        let before = Stat::from_metadata(fs::metadata(path)?)?;
        let mut file = axlauncher_storage::open_for_read(path)?;
        if Stat::from_metadata(file.metadata()?)? != before {
            continue;
        }
        let result = read(&mut file, &mut buffer, before, retry)?;
        if let Some(result) = result
            && Stat::from_metadata(file.metadata()?)? == before
            && Stat::from_metadata(fs::metadata(path)?)? == before
        {
            return Ok(result);
        }
    }
    Err(HashError::Unstable)
}

fn stream(
    file: &mut File,
    buffer: &mut [u8],
    canceled: &impl Fn() -> bool,
    mut consume: impl FnMut(&[u8]),
) -> Result<u64, HashError> {
    let mut length = 0;
    loop {
        check_canceled(canceled)?;
        let read = match file.read(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if read == 0 {
            return Ok(length);
        }
        consume(&buffer[..read]);
        length += read as u64;
    }
}

fn check_canceled(canceled: &impl Fn() -> bool) -> Result<(), HashError> {
    if canceled() {
        return Err(HashError::Canceled);
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/content_index/src/hashing.rs"]
mod tests;
