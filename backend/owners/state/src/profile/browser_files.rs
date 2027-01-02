// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::ContentFiles;
use axlauncher_storage::{DirectoryDocument, GameDir, InstanceFiles, ManagedFile, VersionPath};
use std::time::SystemTime;
use std::{
    io,
    path::{Component, Path},
};

#[derive(Clone, Copy)]
pub enum BrowserEdit<'a> {
    CopyTo(&'a Path),
    Recycle(&'a GameDir),
}

fn schematic_source(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    let label = name.to_string_lossy();
    axlauncher_domain::is_portable_directory_name(&label)
        && super::toggle_state(super::ResourceKind::Schematic, &label).is_some()
}

impl ContentFiles {
    // no-trace: the instance import command spans the entire locked batch
    pub fn import_schematics(&self, sources: &[std::path::PathBuf]) -> io::Result<()> {
        if sources.is_empty() || !sources.iter().all(|source| schematic_source(source)) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        InstanceFiles::new(self.directory()).import_files(super::SCHEMATICS_FOLDER, sources)
    }

    // no-trace: the browser command owns the trace for the locked selection
    pub fn copy_schematics(
        &self,
        sources: impl Iterator<Item = (std::path::PathBuf, Option<u64>, Option<SystemTime>)>,
        destination: &Path,
    ) -> io::Result<()> {
        let mut entries = Vec::new();
        for (path, size, modified) in sources {
            self.check_browser_edit(&path, BrowserEdit::CopyTo(destination))?;
            let invalid = io::ErrorKind::InvalidData;
            entries.push((path, size.ok_or(invalid)?, modified.ok_or(invalid)?));
        }
        InstanceFiles::new(self.directory()).copy_files(&entries, destination)
    }

    pub fn check_browser_edit(&self, relative: &Path, edit: BrowserEdit<'_>) -> io::Result<()> {
        if relative.as_os_str().is_empty()
            || !relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let BrowserEdit::Recycle(game) = edit else {
            return Ok(());
        };
        let root = self.directory();
        if protected(root, relative) || launch_file(game, root, relative) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    pub fn edit_browser_entry(
        &self,
        relative: &Path,
        size: Option<u64>,
        modified: SystemTime,
        edit: BrowserEdit<'_>,
    ) -> io::Result<()> {
        self.check_browser_edit(relative, edit)?;
        let files = InstanceFiles::new(self.directory());
        match edit {
            BrowserEdit::CopyTo(destination) => {
                files.copy_entry(relative, size, modified, destination)
            }
            BrowserEdit::Recycle(_) => files.recycle_entry(relative, size, modified),
        }
    }
}

fn protected(root: &Path, relative: &Path) -> bool {
    let Some(first) = relative.iter().next() else {
        return true;
    };
    let profile = DirectoryDocument::Profile.path(root);
    profile
        .file_name()
        .is_some_and(|name| first.eq_ignore_ascii_case(name))
        || [
            ManagedFile::InstanceContentCache,
            ManagedFile::InstanceContentStaging,
            ManagedFile::InstancePackLock,
            ManagedFile::InstancePackBackup,
            ManagedFile::InstanceRuntime,
            ManagedFile::MinecraftPrivate,
        ]
        .into_iter()
        .any(|path| first.eq_ignore_ascii_case(path.relative_path().as_os_str()))
}

fn launch_file(game: &GameDir, root: &Path, relative: &Path) -> bool {
    let Some(first) = relative.iter().next() else {
        return true;
    };
    let matches = |path: &Path| {
        path.file_name()
            .is_some_and(|name| first.eq_ignore_ascii_case(name))
    };
    if root == game.root() {
        return [game.versions(), game.libraries(), game.assets()]
            .into_iter()
            .any(matches);
    }
    if root.parent() != Some(game.versions()) {
        return false;
    }
    let Some(id) = root.file_name().and_then(|name| name.to_str()) else {
        return true;
    };
    [
        VersionPath::Document,
        VersionPath::ClientJar,
        VersionPath::LocalNatives,
    ]
    .into_iter()
    .any(|kind| matches(&game.version_path(id, kind)))
}
