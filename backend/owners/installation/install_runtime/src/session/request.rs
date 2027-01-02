// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axlauncher_install::prepare::Progress;
use axlauncher_network::ReqwestNetwork;
use axlauncher_spi::{AdjunctLoader, LoaderKind};
use axlauncher_storage::{DataDir, DataPath, GameDir, GameLayout, RunMode};
use axlauncher_worker::Cancellation;

#[derive(Clone)]
pub struct Target {
    game_version: String,
    loader: Option<(LoaderKind, Option<String>)>,
    adjuncts: Vec<AdjunctLoader>,
}

impl Target {
    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn new(game_version: String, loader: Option<(LoaderKind, Option<String>)>) -> Self {
        Self {
            game_version,
            loader,
            adjuncts: Vec::new(),
        }
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn with_adjuncts(mut self, adjuncts: Vec<AdjunctLoader>) -> Self {
        self.adjuncts = adjuncts;
        self
    }

    pub fn game_version(&self) -> &str {
        &self.game_version
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn loader(&self) -> Option<(LoaderKind, Option<&str>)> {
        self.loader
            .as_ref()
            .map(|(kind, build)| (*kind, build.as_deref()))
    }

    // no-trace: pure query over the requested additional loaders
    pub fn has_adjuncts(&self) -> bool {
        !self.adjuncts.is_empty()
    }

    // no-trace: copies the requested additional loaders for install sequencing
    pub fn adjuncts(&self) -> impl Iterator<Item = AdjunctLoader> + '_ {
        self.adjuncts.iter().cloned()
    }
}

pub struct JavaPaths {
    registered: Vec<PathBuf>,
    preferred: Vec<(u32, PathBuf)>,
}

impl JavaPaths {
    pub fn new(registered: Vec<PathBuf>, preferred: Vec<(u32, PathBuf)>) -> Self {
        Self {
            registered,
            preferred,
        }
    }

    pub fn into_paths(self) -> (Vec<PathBuf>, Vec<(u32, PathBuf)>) {
        (self.registered, self.preferred)
    }
}

pub struct MinecraftInstall {
    root: PathBuf,
    work: MinecraftWork,
    name: String,
}

enum MinecraftWork {
    Stage(PathBuf),
    Repair(PathBuf),
}

impl MinecraftInstall {
    pub fn staged(game: &GameDir, name: String, staging: PathBuf) -> Self {
        Self {
            root: game.root().to_path_buf(),
            work: MinecraftWork::Stage(staging),
            name,
        }
    }

    pub fn repair(game: &GameDir, name: String, directory: PathBuf) -> Self {
        Self {
            root: game.root().to_path_buf(),
            work: MinecraftWork::Repair(directory),
            name,
        }
    }

    pub fn tree(&self, data: &DataDir) -> GameDir {
        GameDir::new(
            &self.root,
            GameLayout::Minecraft {
                launcher_cache: data.path(DataPath::Cache).to_path_buf(),
            },
        )
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn staging(&self) -> Option<&Path> {
        match &self.work {
            MinecraftWork::Stage(path) => Some(path),
            MinecraftWork::Repair(_) => None,
        }
    }

    pub fn repair_directory(&self) -> Option<&Path> {
        match &self.work {
            MinecraftWork::Repair(path) => Some(path),
            MinecraftWork::Stage(_) => None,
        }
    }
}

pub struct Command {
    pub(super) target: Target,
    pub(super) network: ReqwestNetwork,
    pub(super) concurrency: usize,
    pub(super) java: JavaPaths,
    pub(super) minecraft: Option<MinecraftInstall>,
    pub(super) required_java: Option<u32>,
    pub(super) mods_directory: Option<PathBuf>,
    host_lock: Option<Arc<[fs::File]>>,
    workspace_lock: Option<fs::File>,
}

impl Command {
    // no-trace: constructs an installation command with caller-held locks.
    pub fn new(
        target: Target,
        network: ReqwestNetwork,
        concurrency: usize,
        java: JavaPaths,
    ) -> Self {
        Self {
            target,
            network,
            concurrency,
            java,
            minecraft: None,
            required_java: None,
            mods_directory: None,
            host_lock: None,
            workspace_lock: None,
        }
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn with_mods_directory(mut self, directory: PathBuf) -> Self {
        self.mods_directory = Some(directory);
        self
    }

    pub fn with_minecraft(mut self, install: MinecraftInstall, lock: Arc<[fs::File]>) -> Self {
        self.minecraft = Some(install);
        self.host_lock = Some(lock);
        self
    }

    pub fn with_required_java(mut self, major: u32) -> Self {
        self.required_java = Some(major);
        self
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn with_workspace_lock(mut self, lock: Option<&fs::File>) -> Result<Self, String> {
        self.workspace_lock = lock
            .map(fs::File::try_clone)
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(self)
    }

    pub(super) fn lock(
        &mut self,
        data: &DataDir,
        cancel: &Cancellation,
    ) -> Result<Vec<fs::File>, String> {
        let workspace = self.workspace_lock.take();
        if workspace.is_none() && data.mode() == RunMode::Installed {
            return Err("The caller did not lock the current workspace.".into());
        }
        let mut locks = self
            .lock_game(data, cancel)?
            .iter()
            .map(fs::File::try_clone)
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|error| error.to_string())?;
        locks.extend(workspace);
        Ok(locks)
    }

    fn lock_game(&self, data: &DataDir, cancel: &Cancellation) -> Result<Arc<[fs::File]>, String> {
        if self.required_java.is_some() {
            return Ok(Arc::from([]));
        }
        if let Some(lock) = &self.host_lock {
            return Ok(Arc::clone(lock));
        }
        if self.minecraft.is_some() {
            return Err("The caller did not lock the Minecraft tree.".into());
        }
        data.game()
            .lock_install(|| cancel.is_cancelled())
            .map(|lock| Arc::from([lock]))
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::Interrupted => "Installation cancelled.".to_owned(),
                _ => format!("Cannot lock shared game files: {error}"),
            })
    }
}

#[derive(Clone, Copy)]
pub enum Update {
    Progress(Progress),
    RetryingAfterJava,
    Cancelled,
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/installation/install_runtime/src/session/request.rs"]
mod tests;
