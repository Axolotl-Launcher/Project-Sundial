// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Resumable partial files and their machine-cache registry.

use crate::{DataDir, DataPath, Document, ManagedFile, write_atomic};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct DigestIdentity {
    algorithm: String,
    hex: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct EtagIdentity {
    resource_sha256: String,
    etag: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartialIdentity {
    size: u64,
    digest: Option<DigestIdentity>,
    validator: Option<EtagIdentity>,
}
impl PartialIdentity {
    pub fn digest(size: u64, algorithm: &str, hex: &str) -> io::Result<Self> {
        if !matches!(algorithm, "sha1" | "sha512")
            || hex.is_empty()
            || !hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            size,
            digest: Some(DigestIdentity {
                algorithm: algorithm.into(),
                hex: hex.to_ascii_lowercase(),
            }),
            validator: None,
        })
    }
    pub fn validated(size: u64, resource: &str, etag: &[u8]) -> io::Result<Self> {
        if etag.is_empty()
            || etag.starts_with(b"W/")
            || etag.iter().any(|b| *b < 0x20 || *b == 0x7f)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let resource_sha256 = hex::encode(Sha256::digest(resource.as_bytes()));
        let etag = String::from_utf8(etag.to_vec()).map_err(|_| io::ErrorKind::InvalidInput)?;
        Ok(Self {
            size,
            digest: None,
            validator: Some(EtagIdentity {
                resource_sha256,
                etag,
            }),
        })
    }
}
#[derive(Serialize, Deserialize)]
struct Journal {
    schema: u8,
    #[serde(flatten)]
    identity: PartialIdentity,
    done: Vec<[u64; 2]>,
    updated: u64,
}
fn intervals_valid(done: &[[u64; 2]], size: u64) -> bool {
    done.iter().all(|[a, b]| a < b && *b <= size) && done.windows(2).all(|w| w[0][1] < w[1][0])
}
fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

struct Paths {
    destination: PathBuf,
    part: PathBuf,
    journal: PathBuf,
}
impl Paths {
    fn new(path: &Path) -> io::Result<Self> {
        let destination = std::path::absolute(path)?;
        let parent = destination.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let name = destination.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        Ok(Self {
            part: ManagedFile::PartialDownload(name).path(parent),
            journal: ManagedFile::PartialDownloadJournal(name).path(parent),
            destination,
        })
    }
    fn locked_file(&self, create: bool) -> io::Result<Option<File>> {
        if let Ok(m) = self.part.symlink_metadata()
            && !m.is_file()
        {
            return Ok(None);
        }
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .create(create)
            .truncate(false)
            .open(&self.part)?;
        match f.try_lock() {
            Ok(()) => Ok(Some(f)),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }
    fn read(&self, id: &PartialIdentity) -> io::Result<Option<Journal>> {
        match self.journal.symlink_metadata() {
            Ok(m) if m.is_file() && m.len() <= 4 * 1024 * 1024 => {}
            Ok(_) => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        }
        Ok(serde_json::from_slice::<Journal>(&fs::read(&self.journal)?)
            .ok()
            .filter(|j| j.schema == 1 && j.identity == *id && intervals_valid(&j.done, id.size)))
    }
    fn remove(&self) -> io::Result<()> {
        remove(&self.journal)?;
        remove(&self.part)
    }
}

pub struct ResumableStage {
    file: File,
    paths: Paths,
    data: DataDir,
    journal: Journal,
}
impl ResumableStage {
    pub fn open(
        data: &DataDir,
        destination: &Path,
        identity: PartialIdentity,
    ) -> io::Result<Option<Self>> {
        match Self::open_partial(data, destination, identity) {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::PermissionDenied
                        | io::ErrorKind::InvalidFilename
                        | io::ErrorKind::IsADirectory
                        | io::ErrorKind::NotADirectory
                        | io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                tracing::warn!(kind = ?error.kind(), "partial staging unavailable, using temporary file");
                Ok(None)
            }
            result => result,
        }
    }
    fn open_partial(
        data: &DataDir,
        destination: &Path,
        identity: PartialIdentity,
    ) -> io::Result<Option<Self>> {
        let paths = Paths::new(destination)?;
        fs::create_dir_all(paths.part.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let Some(mut file) = paths.locked_file(true)? else {
            return Ok(None);
        };
        let old = paths
            .read(&identity)?
            .filter(|_| file.metadata().is_ok_and(|m| m.len() == identity.size));
        if old.is_none() {
            remove(&paths.journal)?;
            file.set_len(0)?;
            file.set_len(identity.size)?;
            file.seek(SeekFrom::Start(0))?;
        }
        let journal = old.unwrap_or(Journal {
            schema: 1,
            identity,
            done: Vec::new(),
            updated: timestamp(),
        });
        let mut s = Self {
            file,
            paths,
            data: data.clone(),
            journal,
        };
        s.sync_unverified()?;
        let Err(error) = s.checkpoint() else {
            return Ok(Some(s));
        };
        tracing::warn!(kind = ?error.kind(), "could not initialize partial download metadata");
        if let Err(cleanup) = s.paths.remove() {
            tracing::warn!(kind = ?cleanup.kind(), "could not clean up partial download");
        }
        Ok(None)
    }
    pub fn file(&mut self) -> &mut File {
        &mut self.file
    }
    /// Opens a writer that shares this stage's lock and file position.
    pub fn try_clone_file(&self) -> io::Result<File> {
        self.file.try_clone()
    }
    pub fn intervals(&self) -> &[[u64; 2]] {
        &self.journal.done
    }
    pub fn record(&mut self, done: &[[u64; 2]]) -> io::Result<()> {
        if !intervals_valid(done, self.journal.identity.size) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.sync_unverified()?;
        self.journal.done = done.to_vec();
        // The last durable checkpoint still describes a safe subset of these intervals.
        if let Err(error) = self.checkpoint() {
            tracing::warn!(kind = ?error.kind(), "could not persist partial download progress");
        }
        Ok(())
    }
    fn sync_unverified(&self) -> io::Result<()> {
        if self.journal.identity.digest.is_none() {
            self.file.sync_data()?;
        }
        Ok(())
    }
    fn checkpoint(&mut self) -> io::Result<()> {
        self.journal.updated = timestamp();
        write_atomic(&self.paths.journal, &serde_json::to_vec(&self.journal)?)?;
        registry(&self.data, |entries| {
            let updated = self.journal.updated;
            let created = entries
                .iter()
                .find(|e| e.path == self.paths.destination)
                .map_or(updated, |e| e.created);
            entries.retain(|e| e.path != self.paths.destination);
            entries.push(Entry {
                path: self.paths.destination.clone(),
                size: self.journal.identity.size,
                created,
                updated,
            });
            Ok(())
        })
    }
    pub fn commit(self, destination: &Path) -> io::Result<()> {
        if std::path::absolute(destination)? != self.paths.destination
            || self.intervals() != [[0, self.journal.identity.size]]
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.file.sync_all()?;
        fs::rename(&self.paths.part, destination)?;
        if let Err(error) = remove(&self.paths.journal) {
            tracing::warn!(kind = ?error.kind(), "could not remove completed download journal");
        }
        self.unregister();
        Ok(())
    }
    pub fn discard(self) -> io::Result<()> {
        self.paths.remove()?;
        self.unregister();
        Ok(())
    }
    fn unregister(&self) {
        if let Err(error) = registry(&self.data, |e| {
            e.retain(|x| x.path != self.paths.destination);
            Ok(())
        }) {
            tracing::warn!(kind = ?error.kind(), "could not unregister partial download");
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    size: u64,
    created: u64,
    updated: u64,
}
fn registry<T>(
    data: &DataDir,
    update: impl FnOnce(&mut Vec<Entry>) -> io::Result<T>,
) -> io::Result<T> {
    let _lock = data.lock_document(Document::PartialDownloads)?;
    let path = data.path(DataPath::PartialDownloads);
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => b"[]".to_vec(),
        Err(e) => return Err(e),
    };
    let mut entries: Vec<Entry> = serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        tracing::warn!(
            line = error.line(),
            "rebuilding malformed partial download registry"
        );
        Vec::new()
    });
    let result = update(&mut entries)?;
    write_atomic(path, &serde_json::to_vec(&entries)?)?;
    Ok(result)
}
#[derive(Clone, Copy)]
pub struct PartialPolicy {
    pub max_age: Duration,
    pub max_bytes: u64,
}
impl Default for PartialPolicy {
    fn default() -> Self {
        Self {
            max_age: Duration::from_secs(7 * 86400),
            max_bytes: 4 * 1024 * 1024 * 1024,
        }
    }
}
pub fn sweep_partial_downloads(data: &DataDir, policy: PartialPolicy) -> io::Result<u64> {
    registry(data, |entries| sweep_entries(entries, policy))
}

fn sweep_entries(entries: &mut Vec<Entry>, policy: PartialPolicy) -> io::Result<u64> {
    entries.sort_by_key(|entry| entry.updated);
    let (mut total, present) = collect_present(entries.drain(..))?;
    let mut reclaimed = 0u64;
    let now = timestamp();
    for (entry, paths) in present {
        if !expired(&entry, now, policy) && total <= policy.max_bytes {
            entries.push(entry);
            continue;
        }
        let file = match paths.locked_file(false) {
            Ok(Some(file)) => file,
            Ok(None) => {
                entries.push(entry);
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                remove(&paths.journal)?;
                continue;
            }
            Err(e) => return Err(e),
        };
        let size = file.metadata()?.len();
        paths.remove()?;
        total = total.saturating_sub(size);
        reclaimed = reclaimed.saturating_add(size);
    }
    Ok(reclaimed)
}

fn collect_present(entries: impl Iterator<Item = Entry>) -> io::Result<(u64, Vec<(Entry, Paths)>)> {
    let mut total = 0u64;
    let mut present = Vec::new();
    for entry in entries {
        let paths = Paths::new(&entry.path)?;
        let metadata = match paths.part.symlink_metadata() {
            Ok(metadata) if metadata.is_file() => metadata,
            Ok(_) => {
                remove(&paths.journal)?;
                continue;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                remove(&paths.journal)?;
                continue;
            }
            Err(error) => return Err(error),
        };
        total = total.saturating_add(metadata.len());
        present.push((entry, paths));
    }
    Ok((total, present))
}

fn expired(entry: &Entry, now: u64, policy: PartialPolicy) -> bool {
    now.saturating_sub(entry.updated) > policy.max_age.as_secs()
}
#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/atomic_file/partial.rs"]
mod tests;
