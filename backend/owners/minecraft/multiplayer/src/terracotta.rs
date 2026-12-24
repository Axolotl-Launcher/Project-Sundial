// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Failure, GameStatus, Invite, Node, Probes, nodes::candidates};
use axlauncher_launch::{contained::ContainedChild, listener::listener};
use axlauncher_network::{
    DnsResolution,
    minecraft_status::rooms::{helper, local_game},
};
use axlauncher_storage::{
    AccountPaths, helper_parent,
    rooms::{HelperFiles, Lease},
};
use serde::Deserialize;
use std::{
    num::NonZeroU16,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tokio::time::sleep;

const POLL: Duration = Duration::from_millis(500);

pub struct Terracotta {
    child: ContainedChild,
    files: HelperFiles,
    _lease: Lease,
    control: NonZeroU16,
    worker: u32,
    index: u32,
    destination: Option<NonZeroU16>,
}

pub struct RoomClient {
    pub executable: PathBuf,
    pub runtime: Option<PathBuf>,
}

#[derive(Deserialize)]
struct State {
    state: String,
    index: u32,
    room: Option<String>,
    url: Option<String>,
    #[serde(rename = "type")]
    reason: Option<u8>,
}
#[derive(Deserialize)]
struct Port {
    port: NonZeroU16,
}
#[derive(Deserialize)]
struct Info {
    version: String,
}

impl Terracotta {
    /// Unmodified executable inside the upstream v0.4.2 Windows x86_64 archive.
    pub const SHA256: &str = "74c10568a7fea9c1d38cf8d2d4ca90baf1517f8e5a26c63d3349db70bc449796";
    pub const RUNTIME_SHA256: &str =
        "475ab98b7722e965bd38c8fa6ed23502309582ccf294ff1061cb290c7988f0d1";

    pub async fn join(
        paths: &AccountPaths,
        source: &RoomClient,
        invite: &Invite,
        player: &str,
        probes: &Probes,
        dns: DnsResolution,
        manual: Option<Node>,
    ) -> Result<(Self, String, GameStatus), Failure> {
        let Invite::Terracotta { code, .. } = invite else {
            return Err(Failure::Invite);
        };
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return Err(Failure::Platform);
        }
        let results = match probes.recent(dns) {
            Some(recent) => recent,
            None => probes.refresh(dns, |_| {}).await,
        };
        let selected = candidates(&results, manual)?;
        let mut session = Self::start(paths, source).await?;
        let request = parameters(code, player, &selected);
        session.get("state/guesting", &request).await?;
        let port = session.wait(code).await?;
        let status = local_game(port.get()).await.ok_or(Failure::Unreachable)?;
        session.destination = Some(port);
        session.check().await?;
        if let Some(node) = manual {
            probes.succeeded(node)
        }
        Ok((session, format!("127.0.0.1:{port}"), status))
    }

    async fn start(paths: &AccountPaths, source: &RoomClient) -> Result<Self, Failure> {
        let lease = Lease::terracotta(paths).map_err(|_| Failure::Busy)?;
        if HelperFiles::other_terracotta().map_err(|_| Failure::Busy)? {
            return Err(Failure::Busy);
        }
        let files = lease
            .stage(&source.executable, Self::SHA256)
            .map_err(|_| Failure::Helper)?;
        if let Some(runtime) = &source.runtime {
            files
                .stage_runtime(runtime, Self::RUNTIME_SHA256)
                .map_err(|_| Failure::Helper)?;
        }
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
        let worker = listener(control).ok_or(Failure::Ownership)?;
        let mut session = Self {
            child,
            files,
            _lease: lease,
            control,
            worker,
            index: 0,
            destination: None,
        };
        let info: Info = serde_json::from_slice(&session.get("meta", &[]).await?)
            .map_err(|_| Failure::Version)?;
        if info.version != "0.4.2" {
            return Err(Failure::Version);
        }
        let initial = session.state().await?;
        if initial.state != "waiting" {
            return Err(Failure::Busy);
        }
        session.index = initial.index;
        Ok(session)
    }

    fn owned(&self) -> bool {
        listener(self.control) == Some(self.worker)
            && helper_parent(self.worker, self.files.executable()) == Some(self.child.id())
    }
    async fn get(&self, route: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, Failure> {
        if !self.owned() {
            return Err(Failure::Ownership);
        }
        helper(self.control.get(), route, query)
            .await
            .map_err(|_| Failure::Helper)
    }
    async fn state(&self) -> Result<State, Failure> {
        serde_json::from_slice(&self.get("state", &[]).await?).map_err(|_| Failure::Protocol)
    }
    async fn wait(&mut self, code: &str) -> Result<NonZeroU16, Failure> {
        let start = Instant::now();
        let mut port = None;
        while port.is_none() && start.elapsed() < Duration::from_secs(40) {
            sleep(POLL).await;
            let state = self.state().await?;
            port = advance(&mut self.index, state, code)?;
        }
        port.ok_or(Failure::Timeout)
    }
    pub async fn status(&self) -> Option<GameStatus> {
        local_game(self.destination?.get()).await
    }
    pub async fn check(&mut self) -> Result<(), Failure> {
        let state = self.state().await?;
        if state.index < self.index {
            return Ok(());
        }
        self.index = state.index;
        if state.state == "exception" {
            return Err(exception(state.reason));
        }
        if state.state != "guest-ok" || self.destination != Some(address(state.url.as_deref())?) {
            return Err(Failure::Lost);
        }
        Ok(())
    }
    pub async fn stop(mut self) -> Result<(), Failure> {
        let reset = self.reset().await;
        self.child.stop_tree().map_err(|_| Failure::Helper)?;
        reset
    }
    async fn reset(&self) -> Result<(), Failure> {
        self.get("state/ide", &[]).await?;
        if self.state().await?.state != "waiting" {
            return Err(Failure::Lost);
        }
        Ok(())
    }
}

async fn port_file(files: &HelperFiles) -> Result<NonZeroU16, Failure> {
    for _ in 0..100 {
        match files.port() {
            Ok(bytes) => {
                return serde_json::from_slice::<Port>(&bytes)
                    .map(|p| p.port)
                    .map_err(|_| Failure::Port);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                sleep(Duration::from_millis(100)).await
            }
            Err(_) => return Err(Failure::Port),
        }
    }
    Err(Failure::Timeout)
}

fn parameters<'a>(
    code: &'a str,
    player: &'a str,
    selected: &[Node],
) -> Vec<(&'static str, &'a str)> {
    let mut query = vec![("room", code), ("player", player)];
    for node in selected.iter().filter(|n| !n.builtin) {
        query.push(("public_nodes", node.endpoint));
    }
    query
}

fn advance(index: &mut u32, state: State, code: &str) -> Result<Option<NonZeroU16>, Failure> {
    if state.index <= *index {
        return Ok(None);
    }
    *index = state.index;
    match state.state.as_str() {
        "guest-connecting" | "guest-starting" if state.room.as_deref() == Some(code) => Ok(None),
        "guest-ok" => address(state.url.as_deref()).map(Some),
        "exception" => Err(exception(state.reason)),
        _ => Err(Failure::Protocol),
    }
}

fn address(raw: Option<&str>) -> Result<NonZeroU16, Failure> {
    let text = match raw {
        Some("127.0.0.1") => "25565",
        Some(s) => s.strip_prefix("127.0.0.1:").ok_or(Failure::Port)?,
        None => return Err(Failure::Port),
    };
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Failure::Port);
    }
    text.parse().map_err(|_| Failure::Port)
}

fn exception(reason: Option<u8>) -> Failure {
    match reason {
        Some(0) => Failure::HostOffline,
        Some(1) => Failure::Lost,
        Some(2) => Failure::GuestProxy,
        Some(3) => Failure::HostProxy,
        Some(4) => Failure::Closed,
        _ => Failure::Protocol,
    }
}
#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/multiplayer/src/terracotta.rs"]
mod tests;
