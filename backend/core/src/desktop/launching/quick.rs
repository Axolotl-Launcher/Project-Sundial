// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A read-only inventory for the selected instance. World names are not paths.
use super::{Instance, LaunchFailure, LaunchJob};
use axlauncher_domain::home::Server;
pub use axlauncher_launch::plan::quick_play::Destination;
use axlauncher_seed_map::world_import;
use axlauncher_storage::{DiagnosticDirectory, ManagedFile};
use std::{io, path::Path};

#[derive(Default)]
pub struct Inventory {
    pub worlds: Vec<World>,
    pub servers: Vec<Server>,
    pub mods: Option<usize>,
    pub issue: Option<String>,
}

pub struct World {
    pub name: String,
    pub folder: String,
    pub last: Option<u64>,
    pub mode: Option<i32>,
    pub hardcore: bool,
    pub day: Option<i64>,
    pub busy: bool,
    pub icon: Option<std::path::PathBuf>,
}

pub fn needs_install(instance: &Instance) -> bool {
    instance.profile().is_some_and(|p| {
        matches!(
            p.install.status,
            axlauncher_state::profile::InstallStatus::NotInstalled
                | axlauncher_state::profile::InstallStatus::Failed
        )
    })
}

pub fn supported(instance: &Instance) -> bool {
    instance
        .game()
        .and_then(|g| g.base())
        .is_some_and(supported_version)
}

fn supported_version(version: &str) -> bool {
    let mut parts = version.split(['.', '-']);
    match (
        parts.next().and_then(|s| s.parse::<u32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
    ) {
        (Some(1), Some(minor)) => minor >= 20,
        (Some(major), Some(_)) => major >= 26,
        _ => false,
    }
}

pub fn inventory(instance: &Instance) -> io::Result<Inventory> {
    let root = instance.location().working_directory();
    let directory = DiagnosticDirectory::open(root)?;
    let mut result = Inventory::default();
    match axlauncher_state::profile::count_enabled_mods(root) {
        Ok(count) => result.mods = Some(count),
        Err(error) => result.issue = Some(error.to_string()),
    }
    match servers(&directory) {
        Ok(entries) => result.servers = entries,
        Err(error) => result.issue = Some(error.to_string()),
    }
    let folders = axlauncher_state::profile::data_pack_worlds(root)?;
    for folder in folders {
        match world(&directory, root, &folder) {
            Ok(world) => result.worlds.push(world),
            Err(error) => result.issue = Some(error.to_string()),
        }
    }
    result.worlds.sort_by_key(|w| std::cmp::Reverse(w.last));
    Ok(result)
}

fn servers(root: &DiagnosticDirectory) -> io::Result<Vec<Server>> {
    let file = match root.file(&ManagedFile::InstanceServers.relative_path()) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let entries = world_import::saved_servers(file)?;
    Ok(entries
        .into_iter()
        .filter(|s| Destination::server(&s.ip).is_some())
        .map(|s| Server {
            name: s.name,
            address: s.ip.trim().to_owned(),
        })
        .collect())
}

fn world(root: &DiagnosticDirectory, path: &Path, folder: &str) -> io::Result<World> {
    let relative = ManagedFile::InstanceSaves.relative_path().join(folder);
    let dir = root.directory(&relative)?;
    let level = dir.file(&ManagedFile::WorldMarker.relative_path())?;
    let modified = level
        .metadata()?
        .modified()
        .ok()
        .and_then(|v| v.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    let info = world_import::summary(level)?;
    let last = info
        .last_played
        .and_then(|v| u64::try_from(v).ok())
        .map(|v| v / 1000)
        .or(modified);
    let icon = dir
        .file(&ManagedFile::WorldIcon.relative_path())
        .ok()
        .map(|_| ManagedFile::WorldIcon.path(&path.join(relative)));
    let name = if info.name.trim().is_empty() {
        folder.to_owned()
    } else {
        info.name
    };
    Ok(World {
        name,
        folder: folder.into(),
        last,
        mode: info.mode,
        hardcore: info.hardcore,
        day: info.ticks.map(|t| t / 24000 + 1),
        busy: locked(&dir),
        icon,
    })
}

fn locked(world: &DiagnosticDirectory) -> bool {
    match world.file(&ManagedFile::WorldSession.relative_path()) {
        Ok(file) => file.try_lock_shared().is_err(),
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

impl LaunchJob {
    pub fn with_destination(mut self, target: Destination) -> Self {
        self.destination = Some(target);
        self
    }

    pub(super) fn validate_destination(&self) -> Result<(), LaunchFailure> {
        let Some(target) = &self.destination else {
            return Ok(());
        };
        if !supported(&self.instance) {
            return Err(LaunchFailure::Failed(
                "Quick Play requires Minecraft 1.20 or later.".into(),
            ));
        }
        let Some(folder) = target.folder() else {
            return Ok(());
        };
        let path = self.instance_directory();
        let entry = DiagnosticDirectory::open(path)
            .and_then(|root| world(&root, path, folder))
            .map_err(|e| LaunchFailure::Failed(e.to_string()))?;
        if entry.busy {
            return Err(LaunchFailure::Failed("The world is already open.".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/quick.rs"]
mod tests;

pub fn server_status(
    runtime: &crate::desktop::DesktopRuntime,
    addresses: Vec<String>,
) -> std::collections::HashMap<String, Option<(u32, u32)>> {
    use futures::{StreamExt, stream};
    runtime.drive_owner_work(
        stream::iter(addresses)
            .map(|address| async move {
                let status = players(&address).await;
                (address, status)
            })
            .buffer_unordered(4)
            .collect(),
    )
}
async fn players(address: &str) -> Option<(u32, u32)> {
    let (host, port) = axlauncher_launch::plan::quick_play::server_endpoint(address)?;
    let reply = axlauncher_network::minecraft_status::status(host, port)
        .await
        .ok()?;
    let json = serde_json::from_slice::<serde_json::Value>(&reply).ok()?;
    let players = json.get("players")?;
    Some((
        players.get("online")?.as_u64()?.try_into().ok()?,
        players.get("max")?.as_u64()?.try_into().ok()?,
    ))
}
