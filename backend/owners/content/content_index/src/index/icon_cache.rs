// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use axlauncher_domain::content::ProjectRef;
use axlauncher_storage::ManagedFile;
use md5::{Digest, Md5};
use rusqlite::{Transaction, params};

use crate::IndexError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconFormat {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl IconFormat {
    pub(super) const ALL: [Self; 4] = [Self::Png, Self::Jpeg, Self::Gif, Self::Webp];

    /// Image formats accepted for project icons, identified by their signatures.
    // no-trace: pure signature classifier; callers own the cache refresh span.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(Self::Png);
        }
        if bytes.starts_with(b"\xff\xd8\xff") {
            return Some(Self::Jpeg);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(Self::Gif);
        }
        (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")).then_some(Self::Webp)
    }

    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }

    pub(super) fn stored(extension: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|format| format.extension() == extension)
    }
}

pub enum PreparedIcon {
    Image(IconFormat, Vec<u8>),
    Refused,
}

impl PreparedIcon {
    // no-trace: pure payload classifier; refresh callers own download and cache spans.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        match IconFormat::sniff(&bytes) {
            Some(format) => Self::Image(format, bytes),
            None => Self::Refused,
        }
    }
}

#[derive(Clone)]
pub(super) struct CachedIcon {
    pub(super) source_url: String,
    pub(super) format: Option<IconFormat>,
    pub(super) generation: i64,
    pub(super) digest: Option<String>,
}

enum IconFile {
    Valid,
    Corrupt,
    Missing,
    Unavailable,
}

pub(super) struct InvalidIcon {
    pub(super) project: ProjectRef,
    pub(super) format: IconFormat,
    pub(super) source_url: String,
    pub(super) generation: i64,
}

pub(super) enum CachedIconState {
    Valid,
    NotNeeded,
    Missing,
    Invalid(InvalidIconData),
    Unavailable,
}

impl CachedIconState {
    pub(super) fn needed(&self) -> bool {
        !matches!(self, Self::Valid | Self::NotNeeded)
    }

    pub(super) fn invalid(self) -> Option<InvalidIconData> {
        match self {
            Self::Invalid(data) => Some(data),
            _ => None,
        }
    }
}

pub(super) struct InvalidIconData {
    format: IconFormat,
    source_url: String,
    generation: i64,
}

impl InvalidIconData {
    pub(super) fn with_project(self, project: ProjectRef) -> InvalidIcon {
        InvalidIcon {
            project,
            format: self.format,
            source_url: self.source_url,
            generation: self.generation,
        }
    }
}

pub(super) fn discard_icon(
    transaction: &Transaction<'_>,
    root: &Path,
    item: &InvalidIcon,
) -> Result<(), IndexError> {
    let removed = transaction.execute(
        "DELETE FROM project_icon WHERE project_ref = ?1 AND source_url = ?2 AND extension IS ?3 AND generation = ?4",
        params![
            item.project.as_str(),
            item.source_url,
            item.format.extension(),
            item.generation
        ],
    )?;
    if removed == 1 {
        remove_icon(icon_path(root, &item.project, item.format))?;
    }
    Ok(())
}

pub(super) fn check_cached_icon(
    root: &Path,
    project: &ProjectRef,
    cached: Option<&CachedIcon>,
    url: Option<&str>,
) -> CachedIconState {
    let Some(cached) = cached else {
        return CachedIconState::Missing;
    };
    if url.is_some_and(|url| cached.source_url != url) {
        return CachedIconState::Missing;
    }
    let Some(format) = cached.format else {
        return CachedIconState::NotNeeded;
    };
    let Some(digest) = cached.digest.as_deref() else {
        return CachedIconState::Invalid(InvalidIconData {
            format,
            source_url: cached.source_url.clone(),
            generation: cached.generation,
        });
    };
    match inspect_icon_file(root, project, format, digest) {
        IconFile::Valid => CachedIconState::Valid,
        IconFile::Missing | IconFile::Corrupt => CachedIconState::Invalid(InvalidIconData {
            format,
            source_url: cached.source_url.clone(),
            generation: cached.generation,
        }),
        IconFile::Unavailable => CachedIconState::Unavailable,
    }
}

fn inspect_icon_file(
    root: &Path,
    project: &ProjectRef,
    format: IconFormat,
    expected_digest: &str,
) -> IconFile {
    let path = icon_path(root, project, format);
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return IconFile::Missing,
        Err(_) => return IconFile::Unavailable,
    };
    let mut hasher = Md5::new();
    let mut prefix = [0u8; 12];
    let mut total = 0usize;
    let mut buffer = [0u8; 8192];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                copy_prefix(&mut prefix, total, &buffer[..count]);
                total += count;
                hasher.update(&buffer[..count]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return IconFile::Unavailable,
        }
    }
    let prefix_len = total.min(prefix.len());
    if IconFormat::sniff(&prefix[..prefix_len]) != Some(format) {
        return IconFile::Corrupt;
    }
    if hex::encode(hasher.finalize()) != expected_digest {
        return IconFile::Corrupt;
    }
    IconFile::Valid
}

fn copy_prefix(prefix: &mut [u8], total: usize, bytes: &[u8]) {
    if total < prefix.len() {
        let copy = (prefix.len() - total).min(bytes.len());
        prefix[total..total + copy].copy_from_slice(&bytes[..copy]);
    }
}

pub(super) fn remove_icon(path: PathBuf) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub(super) fn icon_path(root: &Path, project: &ProjectRef, format: IconFormat) -> PathBuf {
    let digest = hex::encode(Md5::digest(project.as_str()));
    ManagedFile::ContentIcon {
        digest: &digest,
        extension: format.extension(),
    }
    .path(root)
}
