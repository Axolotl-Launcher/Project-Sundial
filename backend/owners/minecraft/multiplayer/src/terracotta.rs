// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod state;

use crate::{
    Failure, GameStatus, Invite, Node, Probe, Probes, World, Worlds,
    nodes::{guest_nodes, host_nodes},
};
use axlauncher_launch::{contained::ContainedChild, listener::listener};
use axlauncher_network::{
    DnsResolution,
    minecraft_status::rooms::{helper, local_game, terracotta_server_port},
};
use axlauncher_storage::{
    AccountPaths, helper_parent,
    rooms::{HelperFiles, Lease},
};
use serde::Deserialize;
use state::{Opening, Room, State};
use std::{
    num::NonZeroU16,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tokio::time::sleep;

/// Timeout for opening a Terracotta room.
const ROOM_OPEN_TIMEOUT: std::time::Duration = Duration::from_secs(40);
/// Polling interval for Terracotta image status.
#[cfg(windows)]
const IMAGE_POLL_INTERVAL: std::time::Duration = Duration::from_millis(100);
/// Polling interval for the Terracotta port.
const PORT_POLL_INTERVAL: std::time::Duration = Duration::from_millis(100);

const POLL: Duration = Duration::from_millis(500);

pub struct Terracotta {
    worker: Worker,
    room: Room,
}

struct Worker {
    child: ContainedChild,
    files: HelperFiles,
    _lease: Lease,
    control: NonZeroU16,
    pid: u32,
    index: u32,
}

pub struct RoomClient {
    pub executable: PathBuf,
    pub runtime: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Port {
    port: NonZeroU16,
}
#[derive(Deserialize)]
struct Info {
    version: String,
    yggdrasil_port: NonZeroU16,
}

impl Terracotta {
    /// Unmodified executable inside the upstream v0.4.2 Windows x86_64 archive.
    pub const SHA256: &str = "74c10568a7fea9c1d38cf8d2d4ca90baf1517f8e5a26c63d3349db70bc449796";
    pub const RUNTIME_SHA256: &str =
        "475ab98b7722e965bd38c8fa6ed23502309582ccf294ff1061cb290c7988f0d1";

    pub async fn host(
        paths: &AccountPaths,
        source: &RoomClient,
        target: (&Worlds, &World),
        player: &str,
        manual: Option<Node>,
        probes: &Probes,
        dns: DnsResolution,
    ) -> Result<(Self, String, Option<Node>), Failure> {
        let (worlds, world) = target;
        let port = world.port();
        let results = probe_nodes(probes, dns).await?;
        let selected = host_nodes(&results, manual)?;
        let session = worlds
            .guard_scanner(world, async {
                let mut worker = Worker::start(paths, source).await?;
                let request = parameters(None, player, &selected);
                worker.get("state/scanning", &request).await?;
                let room = worker.wait(Opening::Host { port, code: None }).await?;
                let scaffolding = worker.info().await?.yggdrasil_port;
                verify_port(worker.pid, scaffolding, port).await?;
                room.verify(&worker.state().await?)?;
                Ok(Self { worker, room })
            })
            .await?;
        let code = session.room.code.clone();
        Ok((session, code, selected.first().copied()))
    }

    pub async fn join(
        paths: &AccountPaths,
        source: &RoomClient,
        invite: &Invite,
        player: &str,
        probes: &Probes,
        dns: DnsResolution,
    ) -> Result<(Self, String, GameStatus), Failure> {
        let Invite::Terracotta {
            code, suggestion, ..
        } = invite
        else {
            return Err(Failure::Invite);
        };
        let results = probe_nodes(probes, dns).await?;
        let selected = guest_nodes(&results, *suggestion);
        let mut worker = Worker::start(paths, source).await?;
        let request = parameters(Some(code), player, &selected);
        worker.get("state/guesting", &request).await?;
        let room = worker.wait(Opening::Guest(code)).await?;
        let port = room.port;
        let status = local_game(port.get()).await.ok_or(Failure::Unreachable)?;
        room.verify(&worker.state().await?)?;
        if let Some(node) = suggestion
            && selected.contains(node)
        {
            probes.succeeded(*node)
        }
        Ok((Self { worker, room }, format!("127.0.0.1:{port}"), status))
    }

    pub async fn status(&self) -> Option<GameStatus> {
        local_game(self.room.port.get()).await
    }

    pub async fn check(&mut self) -> Result<(), Failure> {
        let state = self.worker.state().await?;
        if state.index < self.worker.index {
            return Ok(());
        }
        self.worker.index = state.index;
        self.room.verify(&state)
    }

    pub async fn stop(mut self) -> Result<(), Failure> {
        let reset = self.worker.reset().await;
        self.worker.child.stop_tree().map_err(|_| Failure::Helper)?;
        reset
    }
}

impl Worker {
    async fn start(paths: &AccountPaths, source: &RoomClient) -> Result<Self, Failure> {
        let lease = Lease::terracotta(paths).map_err(|_| Failure::Busy)?;
        if HelperFiles::other_terracotta().map_err(|_| Failure::Busy)? {
            return Err(Failure::Busy);
        }
        let files = lease
            .stage(&source.executable, Terracotta::SHA256)
            .map_err(|_| Failure::Helper)?;
        files
            .stage_runtime(source.runtime.as_deref(), Terracotta::RUNTIME_SHA256)
            .map_err(|_| Failure::Helper)?;
        let mut command = Command::new(files.executable());
        command
            .arg("--hmcl")
            .arg(files.port_file())
            .current_dir(files.directory())
            .env_clear()
            .env("TMP", files.directory())
            .env("TEMP", files.directory())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(system) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", system);
        }
        let child = ContainedChild::spawn(command).map_err(|_| Failure::Helper)?;
        let control = port_file(&files).await?;
        let pid = listener(control).ok_or(Failure::Ownership)?;
        let mut session = Self {
            child,
            files,
            _lease: lease,
            control,
            pid,
            index: 0,
        };
        session.info().await?;
        let initial = session.state().await?;
        if initial.state != "waiting" {
            return Err(Failure::Busy);
        }
        #[cfg(windows)]
        prepare_easytier(&session.files, pid).await?;
        session.index = initial.index;
        Ok(session)
    }

    fn owned(&self) -> bool {
        listener(self.control) == Some(self.pid)
            && helper_parent(self.pid, self.files.executable()) == Some(self.child.id())
    }
    async fn get(&self, route: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, Failure> {
        if !self.owned() {
            return Err(Failure::Ownership);
        }
        let response = helper(self.control.get(), route, query).await;
        if !self.owned() {
            return Err(Failure::Ownership);
        }
        response.map_err(|_| Failure::Helper)
    }
    async fn info(&self) -> Result<Info, Failure> {
        let info: Info =
            serde_json::from_slice(&self.get("meta", &[]).await?).map_err(|_| Failure::Version)?;
        if info.version != "0.4.2" {
            return Err(Failure::Version);
        }
        Ok(info)
    }
    async fn state(&self) -> Result<State, Failure> {
        serde_json::from_slice(&self.get("state", &[]).await?).map_err(|_| Failure::Protocol)
    }
    async fn wait(&mut self, mut opening: Opening<'_>) -> Result<Room, Failure> {
        let start = Instant::now();
        let mut room = None;
        while room.is_none() && start.elapsed() < ROOM_OPEN_TIMEOUT {
            sleep(POLL).await;
            let state = self.state().await?;
            room = opening.advance(&mut self.index, state)?;
        }
        room.ok_or(Failure::Timeout)
    }
    async fn reset(&self) -> Result<(), Failure> {
        self.get("state/ide", &[]).await?;
        if self.state().await?.state != "waiting" {
            return Err(Failure::Lost);
        }
        Ok(())
    }
}

#[cfg(windows)]
async fn prepare_easytier(files: &HelperFiles, pid: u32) -> Result<(), Failure> {
    // v0.4.2 unpacks its embedded archive concurrently with startup of the HTTP server.
    const IMAGES: &[(u64, &str); 3] = &[
        (
            16_528_384,
            "5371afc6432141813664bd8c50c682010a26c6c409d643960ed1a9fdda115bc7",
        ),
        (
            4_309_504,
            "d7ff40af0e5c62f51ce9ac2b7682502e6cd0f3e7575972b72783325526283b7d",
        ),
        (
            220_032,
            "c7c03a87eac7243ccbe331554624b18803010b740e311fc8cfddb573096eacac",
        ),
    ];
    for _ in 0..100 {
        if files
            .prepare_easytier(pid, IMAGES)
            .map_err(|_| Failure::Helper)?
        {
            return Ok(());
        }
        sleep(IMAGE_POLL_INTERVAL).await;
    }
    Err(Failure::Timeout)
}

async fn verify_port(
    worker: u32,
    scaffolding: NonZeroU16,
    expected: NonZeroU16,
) -> Result<(), Failure> {
    if listener(scaffolding) != Some(worker) {
        return Err(Failure::Ownership);
    }
    let actual = terracotta_server_port(scaffolding).await;
    if listener(scaffolding) != Some(worker) {
        return Err(Failure::Ownership);
    }
    if actual.map_err(|_| Failure::Binding)? != expected {
        return Err(Failure::Binding);
    }
    Ok(())
}

async fn port_file(files: &HelperFiles) -> Result<NonZeroU16, Failure> {
    for _ in 0..100 {
        match files.port() {
            Ok(bytes) => {
                return serde_json::from_slice::<Port>(&bytes)
                    .map(|p| p.port)
                    .map_err(|_| Failure::Port);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => sleep(PORT_POLL_INTERVAL).await,
            Err(_) => return Err(Failure::Port),
        }
    }
    Err(Failure::Timeout)
}

async fn probe_nodes(probes: &Probes, dns: DnsResolution) -> Result<Vec<Probe>, Failure> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err(Failure::Platform);
    }
    Ok(match probes.recent(dns) {
        Some(recent) => recent,
        None => probes.refresh(dns, |_| {}).await,
    })
}

fn parameters<'a>(
    code: Option<&'a str>,
    player: &'a str,
    selected: &[Node],
) -> Vec<(&'static str, &'a str)> {
    let mut query = Vec::new();
    if let Some(code) = code {
        query.push(("room", code));
    }
    query.push(("player", player));
    // Hosts put the shared choice first. EasyTier deduplicates identical connector URLs.
    for node in selected.iter().filter(|n| code.is_none() || !n.builtin) {
        query.push(("public_nodes", node.endpoint));
    }
    query
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/multiplayer/src/terracotta.rs"]
mod tests;
