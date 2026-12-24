// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Failure, GameStatus};
use axlauncher_launch::listener::RunningGame;
use axlauncher_network::minecraft_status::{lan::Discovery, rooms::local_game};
use axlauncher_storage::GameMarker;
use std::{
    collections::HashMap,
    num::NonZeroU16,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct Worlds(Arc<Mutex<HashMap<PathBuf, Game>>>);
#[derive(Clone)]
struct Game {
    attempt: Uuid,
    process: RunningGame,
}
pub struct Launch {
    worlds: Worlds,
    directory: PathBuf,
    attempt: Uuid,
}
impl Drop for Launch {
    fn drop(&mut self) {
        let mut games = self.worlds.0.lock().unwrap_or_else(|e| e.into_inner());
        if games
            .get(&self.directory)
            .is_some_and(|g| g.attempt == self.attempt)
        {
            games.remove(&self.directory);
        }
    }
}

#[derive(Clone)]
pub struct World {
    directory: PathBuf,
    attempt: Uuid,
    port: NonZeroU16,
    pub status: GameStatus,
    pub label: String,
}

impl World {
    pub fn port(&self) -> NonZeroU16 {
        self.port
    }
    pub fn belongs_to(&self, directory: &Path) -> bool {
        self.directory == directory
    }
}

impl Worlds {
    pub fn track(
        &self,
        directory: PathBuf,
        marker: GameMarker,
    ) -> (Launch, impl Fn(u32) + Send + Sync + use<>) {
        let attempt = Uuid::new_v4();
        let worlds = self.clone();
        let guard = Launch {
            worlds: self.clone(),
            directory: directory.clone(),
            attempt,
        };
        let spawned = move |pid| {
            worlds.register(directory.clone(), attempt, pid, marker.clone());
        };
        (guard, spawned)
    }
    fn register(&self, directory: PathBuf, attempt: Uuid, pid: u32, marker: GameMarker) {
        if let Some(process) = RunningGame::spawned(pid, marker) {
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(directory, Game { attempt, process });
        }
    }
    pub fn target(&self, world: &World) -> Result<axlauncher_launch::listener::GamePort, Failure> {
        let selected = self.game(&world.directory)?;
        if selected.attempt != world.attempt {
            return Err(Failure::Ownership);
        }
        selected
            .process
            .target(world.port)
            .ok_or(Failure::Ownership)
    }
    fn game(&self, directory: &Path) -> Result<Game, Failure> {
        self.0
            .lock()
            .map_err(|_| Failure::Interrupted)?
            .get(directory)
            .cloned()
            .ok_or(Failure::NoWorld)
    }
    pub async fn discover(
        &self,
        directory: &Path,
        reported: Option<NonZeroU16>,
    ) -> Result<World, Failure> {
        let game = self.game(directory)?;
        let (port, label) = if let Some(port) = reported {
            (port, String::new())
        } else {
            let mut discovery = Discovery::open().map_err(|_| Failure::NoWorld)?;
            let entries = discovery.scan(Duration::from_secs(4)).await;
            let hint = single(entries)?;
            (hint.port, hint.label)
        };
        if !game.process.owns(port) {
            return Err(Failure::Ownership);
        }
        let status = local_game(port.get()).await.ok_or(Failure::Protocol)?;
        let world = World {
            directory: directory.to_owned(),
            attempt: game.attempt,
            port,
            status,
            label,
        };
        self.verify(&world)?;
        Ok(world)
    }

    pub fn verify(&self, world: &World) -> Result<(), Failure> {
        self.target(world).map(|_| ())
    }
}

fn single(
    mut hints: Vec<axlauncher_network::minecraft_status::lan::Announcement>,
) -> Result<axlauncher_network::minecraft_status::lan::Announcement, Failure> {
    if hints.len() > 1 {
        return Err(Failure::Conflict);
    }
    hints.pop().ok_or(Failure::NoWorld)
}
