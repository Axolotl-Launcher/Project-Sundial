// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The embedded compressed archive of Minecraft item data and its extraction.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path};
use std::sync::LazyLock;

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};

const ARCHIVE: &[u8] = include_bytes!("../assets/minecraft-data.tar.gz");
const MANIFEST: &str = include_str!("../assets/manifest.json");
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Deserialize)]
struct ManifestData {
    archive_sha256: String,
    files: Vec<ManifestFile>,
}

#[derive(Deserialize)]
struct ManifestFile {
    path: String,
    bytes: u64,
    sha256: String,
}

/// One file expected in an extracted bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: [u8; 32],
}

static MANIFEST_DATA: LazyLock<Result<ManifestData, String>> = LazyLock::new(|| {
    let data: ManifestData = serde_json::from_str(MANIFEST)
        .map_err(|error| format!("invalid embedded Minecraft data manifest: {error}"))?;
    if data.files.iter().any(|file| file.bytes > MAX_FILE_BYTES) {
        return Err("embedded Minecraft data manifest exceeds the file size limit".into());
    }
    Ok(data)
});

static MANIFEST_FILES: LazyLock<Result<Vec<BundleFile>, String>> = LazyLock::new(|| {
    MANIFEST_DATA
        .as_ref()
        .map_err(Clone::clone)?
        .files
        .iter()
        .map(|file| {
            Ok(BundleFile {
                path: file.path.clone(),
                bytes: file.bytes,
                sha256: decode_digest(&file.sha256)
                    .ok_or_else(|| format!("invalid digest in manifest for {}", file.path))?,
            })
        })
        .collect()
});

fn manifest_error(message: &str) -> io::Error {
    invalid(message.to_owned())
}

/// The SHA-256 of the embedded archive, as lowercase hexadecimal.
pub fn archive_digest_hex() -> io::Result<&'static str> {
    MANIFEST_DATA
        .as_ref()
        .map(|data| data.archive_sha256.as_str())
        .map_err(|message| manifest_error(message))
}

/// The embedded compressed archive bytes.
pub fn archive_bytes() -> &'static [u8] {
    ARCHIVE
}

/// Every file the archive must produce, in manifest order.
pub fn manifest() -> io::Result<&'static [BundleFile]> {
    MANIFEST_FILES
        .as_ref()
        .map(Vec::as_slice)
        .map_err(|message| manifest_error(message))
}

/// Extracts the embedded archive into `root` and verifies every file.
///
/// `root` must be a private directory: entries are written directly and only
/// manifest paths with normal relative components are accepted.
pub fn unpack_into(root: &Path) -> io::Result<()> {
    let expected: BTreeMap<&str, &BundleFile> = manifest()?
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let decoder = GzDecoder::new(ARCHIVE);
    let mut archive = tar::Archive::new(decoder);
    let mut written = 0_usize;
    for entry in archive.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            return Err(invalid("bundle entry is not a regular file"));
        }
        let path = validated_path(entry.path()?.as_ref())?;
        let Some(file) = expected.get(path.as_str()) else {
            return Err(invalid(format!("unexpected bundle entry: {path}")));
        };
        let destination = root.join(&path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::with_capacity(file.bytes as usize);
        entry
            .by_ref()
            .take(file.bytes.saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 != file.bytes {
            return Err(invalid(format!("unexpected size for bundle entry: {path}")));
        }
        fs::write(&destination, &bytes)?;
        written += 1;
    }
    if written != expected.len() {
        return Err(invalid("bundle is missing manifest files"));
    }
    verify(root)
}

/// Manifest-exact integrity of an extracted bundle under `root`.
pub fn verify(root: &Path) -> io::Result<()> {
    for file in manifest()? {
        read_verified(root, &file.path)?;
    }
    Ok(())
}

/// Reads one manifest file under `root` and verifies its exact bytes.
///
/// Every intermediate directory and the file itself must be a real entry, not
/// a symlink, and the bytes must match the manifest size and SHA-256.
pub fn read_verified(root: &Path, relative: &str) -> io::Result<Vec<u8>> {
    let file = manifest()?
        .iter()
        .find(|file| file.path == relative)
        .ok_or_else(|| invalid(format!("unexpected bundle path: {relative}")))?;
    ensure_real_ancestors(root, relative)?;
    let path = root.join(relative);
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.file_type().is_file() || metadata.len() != file.bytes {
        return Err(invalid(format!("bundle file is invalid: {relative}")));
    }
    let mut bytes = Vec::with_capacity(file.bytes as usize);
    fs::File::open(&path)?
        .take(file.bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    if bytes.len() as u64 != file.bytes || digest != file.sha256 {
        return Err(invalid(format!(
            "bundle file differs from the manifest: {relative}"
        )));
    }
    Ok(bytes)
}

fn ensure_real_ancestors(root: &Path, relative: &str) -> io::Result<()> {
    let mut current = root.to_path_buf();
    let parts: Vec<&str> = relative.split('/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        current.push(part);
        let metadata = fs::symlink_metadata(&current)?;
        if !metadata.file_type().is_dir() {
            return Err(invalid(format!(
                "bundle directory is not a real directory: {part}"
            )));
        }
    }
    Ok(())
}

fn validated_path(path: &Path) -> io::Result<String> {
    let Some(text) = path.to_str() else {
        return Err(invalid("bundle entry path is not UTF-8"));
    };
    if text.contains('\\') || text.is_empty() {
        return Err(invalid("bundle entry path uses an unsupported separator"));
    }
    let relative = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if !relative {
        return Err(invalid("bundle entry path escapes the destination"));
    }
    Ok(text.to_owned())
}

fn decode_digest(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut digest = [0_u8; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(digest)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
#[path = "../../../tests/shared/lab-minecraft/src/bundle.rs"]
mod tests;
