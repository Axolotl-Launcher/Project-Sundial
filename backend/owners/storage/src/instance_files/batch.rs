// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DiagnosticDirectory, InstanceFiles, ensure_directory, require_file, valid_relative};
use cap_fs_ext::MetadataExt;
use cap_std::fs::Metadata;
use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

impl InstanceFiles<'_> {
    // no-trace: the instance import command owns the trace for the locked batch
    pub fn import_files(&self, folder: &str, sources: &[PathBuf]) -> io::Result<()> {
        if !valid_relative(folder) || folder.contains('/') || !ensure_directory(self.0, false)? {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let destination = self.0.join(folder);
        ensure_directory(&destination, true)?;
        let mut batch = FileBatch::new(&destination)?;
        for path in sources {
            require_file(path)?;
            let mut source = fs::File::open(path)?;
            let size = source.metadata()?.len();
            batch.stage(path, &mut source, size)?;
        }
        batch.publish()
    }
}

pub(super) struct FileBatch {
    folder: PathBuf,
    names: BTreeSet<OsString>,
    pending: Vec<(PathBuf, NamedTempFile)>,
}

fn key(name: &OsStr) -> OsString {
    name.to_str().map_or_else(
        || name.to_ascii_lowercase(),
        |name| name.to_lowercase().into(),
    )
}

impl FileBatch {
    pub(super) fn new(folder: &Path) -> io::Result<Self> {
        let folder = folder.canonicalize()?;
        let mut names = BTreeSet::new();
        for entry in fs::read_dir(&folder)? {
            names.insert(key(&entry?.file_name()));
        }
        Ok(Self {
            folder,
            names,
            pending: Vec::new(),
        })
    }

    pub(super) fn stage(
        &mut self,
        source: &Path,
        file: &mut fs::File,
        size: u64,
    ) -> io::Result<()> {
        let name = source.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        if !self.names.insert(key(name)) {
            let kind = io::ErrorKind::AlreadyExists;
            return Err(io::Error::new(kind, format!("{}: {kind}", name.display())));
        }
        let target = self.folder.join(name);
        let mut staged = NamedTempFile::new_in(&self.folder)?;
        if io::copy(file, staged.as_file_mut())? != size {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.pending.push((target, staged));
        Ok(())
    }

    pub(super) fn publish(self) -> io::Result<()> {
        let mut published = Vec::new();
        for (path, staged) in self.pending {
            match staged.persist_noclobber(&path) {
                Ok(file) => published.push((path, file)),
                Err(error) => return rollback(&self.folder, published, error.error),
            }
        }
        Ok(())
    }
}

fn rollback(
    folder: &Path,
    published: Vec<(PathBuf, fs::File)>,
    error: io::Error,
) -> io::Result<()> {
    let directory = DiagnosticDirectory::open(folder)?;
    let mut failure = None;
    for (path, file) in published {
        if let Err(reason) = undo(&directory, &path, file) {
            failure = Some(reason);
        }
    }
    match failure {
        Some(reason) => Err(io::Error::other(format!("{error} (rollback: {reason})"))),
        None => Err(error),
    }
}

fn undo(directory: &DiagnosticDirectory, path: &Path, original: fs::File) -> io::Result<()> {
    let name = Path::new(path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    let current = directory.file(name)?;
    let identity = |file| Metadata::from_file(&file).map(|m| (m.dev(), m.ino()));
    if identity(original)? != identity(current)? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    directory.0.remove_file(name)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/instance_files/batch.rs"]
mod tests;
