// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::{self, File};
use std::io::{self, Seek};
use std::path::Path;
#[cfg(any(windows, test))]
use std::time::Duration;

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

    // no-trace: atomic file commit primitive; callers own the operation span.
    pub fn commit(self, destination: &Path) -> io::Result<()> {
        let started = std::time::Instant::now();
        let result = self
            .0
            .persist(destination)
            .map(|_| ())
            .map_err(|error| error.error);
        report_commit(started, &result);
        result
    }
    // no-trace: durable atomic file commit primitive; callers own the operation span.
    pub fn commit_durable(self, destination: &Path) -> io::Result<()> {
        retry_interrupted(|| self.0.as_file().sync_all())?;
        #[cfg(windows)]
        let result = {
            let staged = self.0.into_temp_path();
            retry_replace(|| atomicwrites::replace_atomic(&staged, destination))
        };
        #[cfg(not(windows))]
        let result = self.commit_replacing(destination);
        result?;
        sync_parent(destination)
    }
    #[cfg(not(windows))]
    fn commit_replacing(self, destination: &Path) -> io::Result<()> {
        let started = std::time::Instant::now();
        let result = persist_retrying(self.0, destination);
        report_commit(started, &result);
        result
    }
    pub fn commit_new(self, destination: &Path) -> io::Result<()> {
        self.0
            .persist_noclobber(destination)
            .map(|_| ())
            .map_err(|error| error.error)
    }
}

fn report_commit(started: std::time::Instant, result: &io::Result<()>) {
    let duration_us = started.elapsed().as_micros() as u64;
    match result {
        Ok(()) => tracing::info!(outcome = "success", duration_us, "atomic file committed"),
        Err(_) => tracing::warn!(
            outcome = "failure",
            duration_us,
            "atomic file commit failed"
        ),
    }
}
pub(crate) const IO_RETRY_LIMIT: u32 = 8;
#[cfg(any(windows, test))]
pub(crate) const REPLACE_RETRY_DELAY: Duration = Duration::from_millis(1);
// no-trace: bounded interrupted-call retry helper; callers own the operation span.
pub(crate) fn retry_interrupted<T>(mut operation: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut attempts: u32 = 0;
    loop {
        match operation() {
            Err(error)
                if error.kind() == io::ErrorKind::Interrupted && attempts < IO_RETRY_LIMIT =>
            {
                attempts += 1;
            }
            result => return result,
        }
    }
}
// no-trace: bounded replace retry helper; callers own the operation span.
#[cfg(any(windows, test))]
pub(crate) fn retry_replace<T>(mut operation: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut attempts: u32 = 0;
    let mut delay = REPLACE_RETRY_DELAY;
    loop {
        match operation() {
            Err(error)
                if (error.kind() == io::ErrorKind::Interrupted
                    || error.kind() == io::ErrorKind::PermissionDenied)
                    && attempts < IO_RETRY_LIMIT =>
            {
                attempts += 1;
                std::thread::sleep(delay);
                delay *= 2;
            }
            result => return result,
        }
    }
}
#[cfg(not(windows))]
fn persist_retrying(mut staged: tempfile::NamedTempFile, destination: &Path) -> io::Result<()> {
    let mut attempts: u32 = 0;
    loop {
        match staged.persist(destination) {
            Ok(_) => return Ok(()),
            Err(error)
                if error.error.kind() == io::ErrorKind::Interrupted
                    && attempts < IO_RETRY_LIMIT =>
            {
                attempts += 1;
                staged = error.file;
            }
            Err(error) => return Err(error.error),
        }
    }
}
// no-trace: parent directory sync primitive; callers own the operation span.
pub(crate) fn sync_parent(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    retry_interrupted(|| {
        File::open(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?.sync_all()
    })?;
    #[cfg(not(unix))]
    let _path = path;
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/storage/src/atomic_file.rs"]
mod tests;
