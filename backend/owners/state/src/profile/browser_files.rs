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

fn schematic_target(
    source: &Path,
    files: &InstanceFiles<'_>,
    targets: &mut std::collections::BTreeSet<String>,
) -> io::Result<String> {
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| axlauncher_domain::is_portable_directory_name(name))
        .filter(|name| {
            super::toggle_state(super::ResourceKind::Schematic, name)
                .is_some_and(|state| state.enabled)
        })
        .ok_or(io::ErrorKind::InvalidInput)?;
    let path = format!("{}/{name}", super::SCHEMATICS_FOLDER);
    if !targets.insert(name.to_lowercase()) || files.read(&path)?.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{name}: {}", io::ErrorKind::AlreadyExists),
        ));
    }
    Ok(path)
}

impl ContentFiles {
    // no-trace: the instance import command spans the entire locked batch
    pub fn import_schematics(&self, sources: &[std::path::PathBuf]) -> io::Result<()> {
        let files = InstanceFiles::new(self.directory());
        let mut targets = std::collections::BTreeSet::new();
        let mut pending = Vec::new();
        for source in sources {
            let path = schematic_target(source, &files, &mut targets)?;
            pending.push((path, source));
        }
        for (path, source) in pending {
            files.install(&path, source)?;
        }
        Ok(())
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
