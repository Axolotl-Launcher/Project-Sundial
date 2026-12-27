// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DiagnosticDirectory, InstanceFiles};
use crate::{
    AtomicFile, instance_folders::read_open_folder, move_instance_folder, recycle_file,
    recycle_folder,
};
use cap_fs_ext::MetadataExt;
use cap_std::fs::{Dir, Metadata};
use std::{fs::File, io, path::Path, time::SystemTime};

impl InstanceFiles<'_> {
    pub fn copy_entry(
        &self,
        relative: &Path,
        size: Option<u64>,
        modified: SystemTime,
        destination: &Path,
    ) -> io::Result<()> {
        let entry = Entry::open(self.0, relative, size, modified)?;
        let folder = destination.canonicalize()?;
        let name = relative.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        entry.copy_to(&folder, &folder.join(name))
    }

    pub fn recycle_entry(
        &self,
        relative: &Path,
        size: Option<u64>,
        modified: SystemTime,
    ) -> io::Result<()> {
        let entry = Entry::open(self.0, relative, size, modified)?;
        if size.is_some() {
            entry.recycle_with(recycle_file)
        } else {
            entry.recycle_with(recycle_folder)
        }
    }
}

struct Entry<'a> {
    root: &'a Path,
    relative: &'a Path,
    parent: DiagnosticDirectory,
    source: Source,
    modified: SystemTime,
    size: Option<u64>,
}

enum Source {
    File(File),
    Folder(Dir),
}

impl Source {
    fn metadata(&self) -> io::Result<Metadata> {
        match self {
            Self::File(file) => Metadata::from_file(file),
            Self::Folder(folder) => folder.dir_metadata(),
        }
    }
}

impl<'a> Entry<'a> {
    fn open(
        root: &'a Path,
        relative: &'a Path,
        size: Option<u64>,
        modified: SystemTime,
    ) -> io::Result<Self> {
        let path = relative.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let name = Path::new(relative.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        let parent = DiagnosticDirectory::open(root)?.directory(path)?;
        let source = if size.is_some() {
            Source::File(parent.file(name)?)
        } else {
            Source::Folder(parent.directory(name)?.0)
        };
        let entry = Self {
            root,
            relative,
            parent,
            source,
            modified,
            size,
        };
        entry.check_stamp()?;
        Ok(entry)
    }

    fn check_stamp(&self) -> io::Result<()> {
        let metadata = self.source.metadata()?;
        if metadata.modified()?.into_std() != self.modified
            || self.size.is_some_and(|size| metadata.len() != size)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    fn copy_to(self, folder: &Path, target: &Path) -> io::Result<()> {
        let source = match &self.source {
            Source::File(file) => return self.copy_file(file, target),
            Source::Folder(source) => source,
        };
        if folder.starts_with(self.root.join(self.relative).canonicalize()?) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let stage = tempfile::tempdir_in(folder)?;
        let destination = Dir::open_ambient_dir(stage.path(), cap_std::ambient_authority())?;
        read_open_folder(source.try_clone()?, Some(destination), &[], |_| true)?;
        self.check_stamp()?;
        move_instance_folder(stage.path(), target)
    }

    fn copy_file(&self, mut file: &File, target: &Path) -> io::Result<()> {
        let mut staged = AtomicFile::new(target)?;
        let copied = io::copy(&mut file, staged.file())?;
        if Some(copied) != self.size {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.check_stamp()?;
        staged.commit_new(target)
    }

    fn recycle_with(self, recycle: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
        // Native trash APIs require the original path. Rewalk it without links before handoff.
        let current = Self::open(self.root, self.relative, self.size, self.modified)?;
        let identity = |metadata: Metadata| (metadata.dev(), metadata.ino());
        if identity(self.parent.0.dir_metadata()?) != identity(current.parent.0.dir_metadata()?)
            || identity(self.source.metadata()?) != identity(current.source.metadata()?)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // Windows requires releasing the selected directory for rename. Keep the parents open.
        #[cfg(windows)]
        if self.size.is_none() {
            drop(current.source);
            drop(self.source);
        }
        recycle(&self.root.join(self.relative))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/instance_files/browser.rs"]
mod tests;
