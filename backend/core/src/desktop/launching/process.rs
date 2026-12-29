// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_launch::FlowError;
use axlauncher_multiplayer::Launch;
use axlauncher_spi::game::{GameObserver, GameSignal, StartupFailure};
use axlauncher_storage::GameAccess;
use std::{
    fs::File,
    sync::{Arc, Mutex, OnceLock, Weak},
    time::Instant,
};

use super::{JavaPreference, LaunchFailure, LaunchJob};

pub(super) fn launch_error(error: FlowError) -> LaunchFailure {
    match error {
        FlowError::Launch {
            source: axlauncher_spi::game::LaunchError::Canceled,
            ..
        } => LaunchFailure::Canceled,
        FlowError::NoMatchingJava { required, .. } => LaunchFailure::JavaRequired(required),
        FlowError::Launch {
            source: axlauncher_spi::game::LaunchError::NotFound(_),
            ..
        } => LaunchFailure::StartupFailed(StartupFailure::SpawnFailed),
        error => LaunchFailure::Failed(error.to_string()),
    }
}

impl LaunchJob {
    pub(super) fn lock_version(&self) -> Result<Option<[File; 2]>, LaunchFailure> {
        if !matches!(self.preference, JavaPreference::Minecraft(_)) {
            return Ok(None);
        }
        let game = &self.request.game_root;
        axlauncher_minecraft_instances::check_writable_tree(game)
            .map_err(|error| LaunchFailure::Failed(error.to_string()))?;
        let lock = |access| game.lock(access).map_err(version_lock_error);
        Ok(Some([
            lock(GameAccess::PlayVersion(self.version_id()))?,
            lock(GameAccess::PlayContent(self.instance_directory()))?,
        ]))
    }

    pub(super) fn record_playtime(&self, started: &OnceLock<Instant>) {
        let Some(started) = started.get() else {
            return;
        };
        let elapsed = started.elapsed();
        let server = self
            .destination
            .as_ref()
            .and_then(|target| target.address());
        let result = match &self.preference {
            JavaPreference::Minecraft(_) => axlauncher_minecraft_instances::record_session(
                &self.request.game_root,
                self.version_id(),
                elapsed,
                server,
            )
            .map_err(|e| e.to_string()),
            JavaPreference::Profile(id) => axlauncher_state::profile::record_playtime(
                self.instance_folder(),
                id,
                jiff::Timestamp::now().as_second().max(0) as u64,
                elapsed.as_secs(),
                server,
            )
            .map_err(|e| e.to_string()),
        };
        if let Err(error) = result {
            tracing::warn!(%error,"could not record playtime");
        }
    }
}

fn version_lock_error(error: axlauncher_storage::LockError) -> LaunchFailure {
    LaunchFailure::Failed(format!("Cannot reserve this Minecraft version: {error}"))
}

/// The game-tree lock ends at spawn while the workspace lock follows the run.
pub(super) fn observer(
    game: File,
    tracking: Weak<Launch>,
    notice: impl Fn(Option<GameSignal>) + Send + Sync + 'static,
) -> (Arc<GameObserver>, Arc<OnceLock<Instant>>) {
    let started = Arc::new(OnceLock::new());
    let game = Mutex::new(Some(game));
    let observed = Arc::clone(&started);
    let observer = move |signal| match signal {
        GameSignal::Spawned(pid) => {
            drop(
                game.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take(),
            );
            observed.get_or_init(Instant::now);
            if let Some(launch) = tracking.upgrade() {
                launch.spawned(pid);
            }
            notice(None);
        }
        GameSignal::WorldStarted => {
            if let Some(launch) = tracking.upgrade() {
                launch.world_started();
            }
        }
        GameSignal::LanPort(port) => {
            if let Some(launch) = tracking.upgrade() {
                launch.reported(port);
            }
        }
        signal => notice(Some(signal)),
    };
    (Arc::new(observer), started)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/process.rs"]
mod tests;
