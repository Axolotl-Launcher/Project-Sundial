// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    io,
    path::{Path, PathBuf},
};

use axlauncher_domain::{memory::MaximumHeap, pack::PackLock};
use axlauncher_launch::version;
use axlauncher_storage::{
    ContentWriterLock, GameAccess, GameDir, ManagedFile, copy_instance_entries, is_real_directory,
};

use crate::{FolderEdits, Game, Settings, check_writable_tree, sidecar, upgrade};

/// A native version reviewed for copying into a new workspace profile.
#[derive(Clone, PartialEq, Eq)]
pub struct NativeUpgradeSource {
    location: ContentLocation,
    document: Vec<u8>,
    game: Game,
    settings: Settings,
}

impl NativeUpgradeSource {
    pub fn minecraft(&self) -> Option<&str> {
        self.game.minecraft()
    }

    pub fn loader(&self) -> Option<&crate::Loader> {
        self.game.loader()
    }

    pub fn memory(&self) -> Option<MaximumHeap> {
        self.settings.memory()
    }

    pub fn copy_to(&self, staging: &Path) -> io::Result<()> {
        let location = &self.location;
        let _edits = FolderEdits::new(&location.tree, &location.folder)?;
        let _idle = location
            .tree
            .lock(GameAccess::EditContent(location.directory()))
            .map_err(io::Error::other)?;
        if location.upgrade_source()? != *self {
            return Err(io::Error::other(
                "The Minecraft instance changed. Preview the upgrade again.",
            ));
        }
        // Shared game directories also contain other versions and launcher account data.
        let files = [
            ManagedFile::InstanceMods,
            ManagedFile::InstanceResourcePacks,
            ManagedFile::InstanceShaderPacks,
            ManagedFile::InstanceScreenshots,
            ManagedFile::InstanceSaves,
            ManagedFile::InstanceServers,
            ManagedFile::InstanceOptions,
        ]
        .map(ManagedFile::relative_path);
        copy_instance_entries(location.directory(), staging, |path| {
            files.iter().any(|file| file == path)
                || matches!(
                    path.to_str(),
                    Some(
                        "config"
                            | "defaultconfigs"
                            | "kubejs"
                            | "scripts"
                            | "resources"
                            | "datapacks"
                    )
                )
        })
    }
}

/// The physical game directory and its launcher-managed content locations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentLocation {
    tree: GameDir,
    folder: String,
    directory: PathBuf,
}

impl ContentLocation {
    pub(super) fn new(tree: GameDir, folder: String, directory: PathBuf) -> Self {
        Self {
            tree,
            folder,
            directory,
        }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn root(&self) -> &Path {
        self.tree.root()
    }

    pub fn accepts_pack_path(&self, relative: &str) -> bool {
        crate::publication::accepts_pack_path(&self.tree, &self.folder, relative)
    }

    pub fn cache(&self) -> PathBuf {
        ManagedFile::MinecraftContentCache.path(&self.directory)
    }

    pub fn staging(&self) -> PathBuf {
        ManagedFile::MinecraftContentStaging.path(&self.directory)
    }

    pub fn read_pack_lock(&self) -> io::Result<Option<PackLock>> {
        self.validate()?;
        let directory = self.tree.versions().join(&self.folder);
        sidecar::read_pack_lock(&directory).map_err(io::Error::from)
    }

    pub fn upgrade_source(&self) -> io::Result<NativeUpgradeSource> {
        let settings = self.validated_settings()?;
        if settings.pack().is_some() {
            return Err(io::Error::other(
                "Unlink the modpack before changing the Minecraft version.",
            ));
        }
        let (game, document) = upgrade::read_version(&self.tree, &self.folder)?;
        Ok(NativeUpgradeSource {
            location: self.clone(),
            document,
            game,
            settings,
        })
    }

    /// Captures the current layout and sidecar of a linked, isolated version.
    pub fn pack_source(&self) -> io::Result<crate::NativePackSource> {
        self.validate()?;
        let directory = self.tree.versions().join(&self.folder);
        if directory != self.directory {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        crate::NativePackSource::read(&self.tree, &self.folder, directory)
    }

    pub fn validate(&self) -> io::Result<()> {
        self.validated_settings().map(drop)
    }

    fn validated_settings(&self) -> io::Result<Settings> {
        check_writable_tree(&self.tree)?;
        let version =
            version::document_path(&self.tree, &self.folder).map_err(|error| match error {
                version::VersionError::Read { source, .. } => source,
                error => io::Error::other(error),
            })?;
        let folder = version.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let settings = sidecar::read(folder)?;
        let directory = if settings.isolated() {
            folder
        } else {
            self.tree.root()
        };
        if directory != self.directory {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "The instance game directory changed.",
            ));
        }
        let private = self.cache();
        let parent = private.parent().ok_or(io::ErrorKind::InvalidInput)?;
        match parent.symlink_metadata() {
            Ok(metadata) if is_real_directory(&metadata) => Ok(settings),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(settings),
            Ok(_) => Err(io::ErrorKind::NotADirectory.into()),
            Err(error) => Err(error),
        }
    }

    pub fn lock(&self) -> io::Result<ContentWriterLock> {
        self.lock_for(ContentWriterLock::for_minecraft)
    }

    pub fn lock_edit(&self) -> io::Result<ContentWriterLock> {
        self.lock_for(ContentWriterLock::for_minecraft_edit)
    }

    fn lock_for(
        &self,
        lock: impl FnOnce(&Path, &Path) -> Result<ContentWriterLock, axlauncher_storage::LockError>,
    ) -> io::Result<ContentWriterLock> {
        self.validate()?;
        let writer = lock(self.root(), &self.directory).map_err(io::Error::from)?;
        self.validate()?;
        Ok(writer)
    }
}
