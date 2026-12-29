// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, read-only access to local folders and ZIP or JAR entries.

use super::{MAX_ENTRY_BYTES, MIB, invalid};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

/// Maximum number of directory and archive entries indexed across enabled packs.
const MAX_FILES: usize = 65_536;
/// Maximum nesting depth when walking a data pack directory.
const MAX_FOLDER_DEPTH: usize = 32;
/// Maximum byte length of a relative data pack path.
const MAX_PATH_BYTES: usize = 512;
/// Maximum on-disk size of one seed map data pack archive.
const MAX_ARCHIVE_BYTES: usize = 256 * MIB;

pub(super) enum Source {
    Folder(PathBuf),
    Archive(Box<ZipArchive<File>>),
}

pub(super) fn safe_path(name: &str) -> bool {
    name.len() <= MAX_PATH_BYTES
        && !name.contains(['\\', ':', '\0'])
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn walk(
    dir: &Path,
    prefix: &str,
    names: &mut BTreeSet<String>,
    count: &mut usize,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        *count += 1;
        if *count > MAX_FILES {
            return Err(invalid("Too many files in data pack"));
        }
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type()?;
        if !safe_path(&name) || kind.is_symlink() || name.matches('/').count() > MAX_FOLDER_DEPTH {
            return Err(invalid(format!("Unsafe data pack path {name}")));
        }
        if kind.is_dir() {
            walk(&entry.path(), &format!("{name}/"), names, count)?;
        } else if kind.is_file() {
            names.insert(name);
        }
    }
    Ok(())
}

pub(super) fn bounded(reader: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid("Data pack exceeds the resource size limit"));
    }
    Ok(bytes)
}

fn archive_names(zip: &ZipArchive<File>) -> io::Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for name in zip.file_names() {
        let name = name?;
        if !safe_path(name.strip_suffix('/').unwrap_or(&name)) {
            return Err(invalid(format!("Unsafe data pack entry {name}")));
        }
        if !name.ends_with('/') {
            names.insert(name.into_owned());
        }
    }
    Ok(names)
}

fn resource_file(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    if !path.symlink_metadata()?.is_file() {
        return Err(invalid("Expected a regular resource file"));
    }
    bounded(File::open(path)?, limit)
}

fn archive_entry(zip: &mut ZipArchive<File>, name: &str, limit: usize) -> io::Result<Vec<u8>> {
    let file = zip.by_name(name)?;
    if file.is_symlink() || file.size() > limit as u64 {
        return Err(invalid(format!("Unsupported data pack entry {name}")));
    }
    bounded(file, limit)
}

impl Source {
    pub(super) fn open(path: &Path, count: &mut usize) -> io::Result<(Self, BTreeSet<String>)> {
        let meta = path.symlink_metadata()?;
        let mut names = BTreeSet::new();
        if meta.is_dir() {
            walk(path, "", &mut names, count)?;
            return Ok((Self::Folder(path.to_owned()), names));
        }
        if !meta.is_file() || meta.len() > MAX_ARCHIVE_BYTES as u64 {
            return Err(invalid(format!(
                "Expected a data pack folder or an archive up to {} MiB",
                MAX_ARCHIVE_BYTES / MIB
            )));
        }
        let zip = ZipArchive::new(File::open(path)?)?;
        *count = count.saturating_add(zip.len());
        if *count > MAX_FILES {
            return Err(invalid("Too many files in data pack archive"));
        }
        let names = archive_names(&zip)?;
        Ok((Self::Archive(Box::new(zip)), names))
    }

    pub(super) fn bytes(&mut self, name: &str, limit: usize) -> io::Result<Vec<u8>> {
        match self {
            Self::Folder(dir) => resource_file(&dir.join(name), limit),
            Self::Archive(zip) => archive_entry(zip, name, limit),
        }
    }

    pub(super) fn json(&mut self, name: &str, budget: &mut usize) -> io::Result<Value> {
        let bytes = self.bytes(name, (*budget).min(MAX_ENTRY_BYTES))?;
        *budget -= bytes.len();
        let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        serde_json::from_slice(body).map_err(|error| invalid(format!("{name} — {error}")))
    }
}
