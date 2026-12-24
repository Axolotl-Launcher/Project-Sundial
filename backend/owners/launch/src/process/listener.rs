// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_storage::{GameMarker, process_start};
use listeners::{Protocol, SocketState};
use std::collections::BTreeSet;
use std::num::NonZeroU16;

#[derive(Clone)]
pub struct RunningGame {
    pid: u32,
    marker: GameMarker,
    start: u64,
}

impl RunningGame {
    pub fn spawned(pid: u32, marker: GameMarker) -> Option<Self> {
        let start = process_start(pid, &marker)?;
        Some(Self { pid, marker, start })
    }

    pub fn owns(&self, port: NonZeroU16) -> bool {
        listener(port) == Some(self.pid)
            && process_start(self.pid, &self.marker) == Some(self.start)
    }
}

/// Reject shared sockets as well as conflicting wildcard and loopback bindings.
pub fn listener(port: NonZeroU16) -> Option<u32> {
    let mut owners = BTreeSet::new();
    for socket in listeners::get_all().ok()? {
        let address = socket.socket;
        if socket.protocol == Protocol::TCP
            && socket.state == SocketState::Listen
            && address.port() == port.get()
            && (address.ip().is_loopback() || address.ip().is_unspecified())
        {
            owners.insert(socket.process.pid);
        }
    }
    if owners.len() != 1 {
        return None;
    }
    owners.first().copied()
}

pub struct GamePort {
    process: RunningGame,
    port: NonZeroU16,
}
impl GamePort {
    pub fn live(&self) -> Option<NonZeroU16> {
        self.process.owns(self.port).then_some(self.port)
    }
}
impl RunningGame {
    pub fn target(&self, port: NonZeroU16) -> Option<GamePort> {
        self.owns(port).then(|| GamePort {
            process: self.clone(),
            port,
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/launch/src/process/listener.rs"]
mod tests;
