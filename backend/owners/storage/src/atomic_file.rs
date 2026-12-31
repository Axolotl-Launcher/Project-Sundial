// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::{self, File};
use std::io::{self, Seek};
use std::path::Path;

pub(crate) mod partial;

pub struct AtomicFile(tempfile::NamedTempFile);

impl AtomicFile {
    // no-trace: Resolves the staging directory without accessing the filesystem.
    pub fn destination_directory(destination: &Path) -> &Path {
        destination
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }

    // no-trace: The enclosing write operation reports staging failures and owns the span.
    pub fn new(destination: &Path) -> io::Result<Self> {
        let parent = Self::destination_directory(destination);
        fs::create_dir_all(parent)?;
        tempfile::NamedTempFile::new_in(parent).map(Self)
    }

    pub fn file(&mut self) -> &mut File {
        self.0.as_file_mut()
    }

    pub fn rewind(&mut self) -> io::Result<&mut File> {
        let file = self.file();
        file.rewind()?;
        Ok(file)
    }

    pub fn commit(self, destination: &Path) -> io::Result<()> {
        let started = std::time::Instant::now();
        let result = self
            .0
            .persist(destination)
            .map(|_| ())
            .map_err(|error| error.error);
        match &result {
            Ok(()) => tracing::info!(
                outcome = "success",
                duration_us = started.elapsed().as_micros() as u64,
                "atomic file committed"
            ),
            Err(_) => tracing::warn!(
                outcome = "failure",
                duration_us = started.elapsed().as_micros() as u64,
                "atomic file commit failed"
            ),
        }
        result
    }

    pub fn commit_durable(self, destination: &Path) -> io::Result<()> {
        self.0.as_file().sync_all()?;
        #[cfg(windows)]
        return atomicwrites::replace_atomic(&self.0.into_temp_path(), destination);
        #[cfg(not(windows))]
        {
            self.commit(destination)?;
            sync_parent(destination)
        }
    }

    pub fn commit_new(self, destination: &Path) -> io::Result<()> {
        self.0
            .persist_noclobber(destination)
            .map(|_| ())
            .map_err(|error| error.error)
    }
}

pub(crate) fn sync_parent(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?.sync_all()?;
    #[cfg(not(unix))]
    let _path = path;
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/storage/src/atomic_file.rs"]
mod tests;
