// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Failure, GameStatus};
use axlauncher_launch::listener::{GamePort, RunningGame};
use axlauncher_network::minecraft_status::{lan::Discovery, rooms::local_game};
use axlauncher_storage::GameMarker;
use futures::{StreamExt, stream};
use std::{
    collections::HashMap,
    num::NonZeroU16,
    sync::{Arc, Mutex},
    time::Duration,
};
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct Worlds(Arc<Mutex<HashMap<Uuid, Game>>>);

#[derive(Clone)]
struct Game {
    process: RunningGame,
    reported: Option<NonZeroU16>,
    revision: u64,
}

pub struct Launch {
    worlds: Worlds,
    marker: GameMarker,
    attempt: Uuid,
}

impl Launch {
    pub fn spawned(&self, pid: u32) {
        let Some(process) = RunningGame::spawned(pid, self.marker.clone()) else {
            return;
        };
        let mut games = self.worlds.0.lock().unwrap_or_else(|e| e.into_inner());
        games.entry(self.attempt).or_insert(Game {
            process,
            reported: None,
            revision: 0,
        });
    }

    pub fn world_started(&self) {
        self.update_port(None);
    }

    pub fn reported(&self, port: NonZeroU16) {
        self.update_port(Some(port));
    }

    fn update_port(&self, port: Option<NonZeroU16>) {
        let mut games = self.worlds.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(game) = games.get_mut(&self.attempt)
            && (port.is_none() || game.reported != port)
        {
            game.reported = port;
            game.revision = game.revision.wrapping_add(1);
        }
    }
}

impl Drop for Launch {
    fn drop(&mut self) {
        let mut games = self.worlds.0.lock().unwrap_or_else(|e| e.into_inner());
        games.remove(&self.attempt);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Candidate {
    attempt: Uuid,
    revision: u64,
    port: NonZeroU16,
}

#[derive(Clone, PartialEq, Eq)]
pub struct World {
    candidate: Candidate,
    pub status: GameStatus,
}

impl World {
    pub fn port(&self) -> NonZeroU16 {
        self.candidate.port
    }
}

impl Worlds {
    pub fn track(&self, marker: GameMarker) -> Launch {
        Launch {
            worlds: self.clone(),
            marker,
            attempt: Uuid::new_v4(),
        }
    }

    pub async fn target(&self, world: &World) -> Result<GamePort, Failure> {
        self.verify(world)?;
        let status = local_game(world.port().get())
            .await
            .ok_or(Failure::Closed)?;
        if status.protocol != world.status.protocol {
            return Err(Failure::Ownership);
        }
        self.listener(world)
    }

    fn listener(&self, world: &World) -> Result<GamePort, Failure> {
        let candidate = world.candidate;
        let game = self
            .0
            .lock()
            .map_err(|_| Failure::Interrupted)?
            .get(&candidate.attempt)
            .cloned()
            .ok_or(Failure::NoWorld)?;
        // A late log can confirm a manually entered or advertised port. Never follow a switch back.
        let confirmed = game.revision == candidate.revision.wrapping_add(1)
            && game.reported == Some(candidate.port);
        if game.revision != candidate.revision && !confirmed {
            return Err(Failure::Ownership);
        }
        game.process
            .target(candidate.port)
            .ok_or(Failure::Ownership)
    }

    pub fn verify(&self, world: &World) -> Result<(), Failure> {
        self.listener(world).map(|_| ())
    }

    fn games(&self) -> Result<HashMap<Uuid, Game>, Failure> {
        let games = self.0.lock().map_err(|_| Failure::Interrupted)?;
        if games.is_empty() {
            return Err(Failure::NoWorld);
        }
        Ok(games.clone())
    }

    pub async fn discover(&self, reported: Option<NonZeroU16>) -> Result<World, Failure> {
        let games = self.games()?;
        let mut candidates = owned(&games, reported, &[]);
        if reported.is_none()
            && candidates.len() < games.len()
            && let Ok(mut discovery) = Discovery::open()
        {
            let ports = discovery
                .scan(Duration::from_millis(1600))
                .await
                .into_iter()
                .map(|a| a.port)
                .collect::<Vec<_>>();
            candidates = owned(&self.games()?, None, &ports);
        }
        if candidates.is_empty() && reported.is_some() {
            return Err(Failure::Ownership);
        }
        if candidates.is_empty() {
            return Err(Failure::NoWorld);
        }
        tokio::time::timeout(Duration::from_secs(2), check_worlds(self, candidates))
            .await
            .map_err(|_| Failure::Timeout)?
    }
}

async fn check_worlds(worlds: &Worlds, candidates: Vec<Candidate>) -> Result<World, Failure> {
    let mut checks = stream::iter(candidates)
        .map(|candidate| async move {
            let status = local_game(candidate.port.get()).await?;
            Some(World { candidate, status })
        })
        .buffer_unordered(4);
    let mut selected = None;
    while let Some(result) = checks.next().await {
        let Some(world) = result else { continue };
        worlds.verify(&world)?;
        if selected.replace(world).is_some() {
            return Err(Failure::Conflict);
        }
    }
    selected.ok_or(Failure::Protocol)
}

fn owned(
    games: &HashMap<Uuid, Game>,
    manual: Option<NonZeroU16>,
    advertised: &[NonZeroU16],
) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    for (&attempt, game) in games {
        let candidate = |port| Candidate {
            attempt,
            revision: game.revision,
            port,
        };
        if let Some(port) = manual.or(game.reported).filter(|p| game.process.owns(*p)) {
            candidates.push(candidate(port));
        } else if manual.is_none() {
            candidates.extend(
                advertised
                    .iter()
                    .copied()
                    .filter(|p| game.process.owns(*p))
                    .map(candidate),
            );
        }
    }
    candidates
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/multiplayer/src/world.rs"]
mod tests;
