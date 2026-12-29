// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Failure, GameStatus};
use axlauncher_launch::listener::{GamePort, RunningGame};
use axlauncher_network::minecraft_status::{
    lan::{Announcement, Discovery},
    rooms::local_game,
};
use axlauncher_storage::GameMarker;
use futures::{StreamExt, stream};
use std::{
    collections::HashMap,
    future::Future,
    num::NonZeroU16,
    sync::{Arc, Mutex},
    time::Duration,
};
use uuid::Uuid;

/// Interval of the world guard scan.
const GUARD_SCAN_INTERVAL: std::time::Duration = Duration::from_millis(500);
/// Timeout for LAN world discovery.
const DISCOVERY_TIMEOUT: std::time::Duration = Duration::from_secs(2);

const LAN_WINDOW: Duration = Duration::from_millis(1600);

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
        self.revalidate(world).await.map(|(target, _)| target)
    }

    async fn revalidate(&self, world: &World) -> Result<(GamePort, GameStatus), Failure> {
        self.verify(world)?;
        let status = local_game(world.port().get())
            .await
            .ok_or(Failure::Closed)?;
        if status.protocol != world.status.protocol {
            return Err(Failure::Ownership);
        }
        Ok((self.listener(world)?, status))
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

    pub(super) async fn guard_scanner<T>(
        &self,
        world: &World,
        opening: impl Future<Output = Result<T, Failure>>,
    ) -> Result<T, Failure> {
        self.target(world).await?;
        let mut discovery = Discovery::open().map_err(|_| Failure::Binding)?;
        self.guard_scans(world, opening, async |duration| {
            discovery.scan(duration).await
        })
        .await
    }

    async fn guard_scans<T>(
        &self,
        world: &World,
        opening: impl Future<Output = Result<T, Failure>>,
        mut scan: impl AsyncFnMut(Duration) -> Vec<Announcement>,
    ) -> Result<T, Failure> {
        self.check_reported_ports(world)?;
        self.check_scan(world, &scan(LAN_WINDOW).await)?;
        tokio::pin!(opening);
        loop {
            let check = scan(GUARD_SCAN_INTERVAL);
            tokio::pin!(check);
            tokio::select! {
                announcements = &mut check => self.check_scan(world, &announcements)?,
                result = &mut opening => {
                    let opened = result?;
                    // Finish the current scan so a simultaneous announcement cannot go unseen.
                    self.check_scan(world, &check.await)?;
                    return Ok(opened);
                }
            }
        }
    }

    fn check_scan(&self, world: &World, announcements: &[Announcement]) -> Result<(), Failure> {
        self.verify(world)?;
        if announcements.iter().any(|a| a.port != world.port()) {
            return Err(Failure::Binding);
        }
        self.check_reported_ports(world)
    }

    fn check_reported_ports(&self, world: &World) -> Result<(), Failure> {
        let conflict = self.games()?.values().any(|game| {
            game.reported
                .is_some_and(|port| port != world.port() && game.process.owns(port))
        });
        if conflict {
            return Err(Failure::Binding);
        }
        Ok(())
    }

    fn games(&self) -> Result<HashMap<Uuid, Game>, Failure> {
        let games = self.0.lock().map_err(|_| Failure::Interrupted)?;
        if games.is_empty() {
            return Err(Failure::NoWorld);
        }
        Ok(games.clone())
    }

    pub async fn discover(
        &self,
        reported: Option<NonZeroU16>,
        previous: Option<&World>,
    ) -> Result<World, Failure> {
        let games = self.games()?;
        let mut candidates = owned(&games, reported, &[]);
        if reported.is_none()
            && candidates.len() < games.len()
            && let Ok(mut discovery) = Discovery::open()
        {
            let ports = discovery
                .scan(LAN_WINDOW)
                .await
                .into_iter()
                .map(|a| a.port)
                .collect::<Vec<_>>();
            candidates = owned(&self.games()?, None, &ports);
        }
        if candidates.is_empty() && reported.is_some() {
            return Err(Failure::Ownership);
        }
        let check = check_worlds(self, candidates, previous);
        tokio::time::timeout(DISCOVERY_TIMEOUT, check)
            .await
            .map_err(|_| Failure::Timeout)?
    }
}

async fn check_worlds(
    worlds: &Worlds,
    candidates: Vec<Candidate>,
    previous: Option<&World>,
) -> Result<World, Failure> {
    if candidates.is_empty() {
        // A missed announcement may still have a live listener. Never rediscover it by port alone.
        let world = previous.ok_or(Failure::NoWorld)?;
        let (_, status) = worlds.revalidate(world).await?;
        return Ok(World {
            candidate: world.candidate,
            status,
        });
    }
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
