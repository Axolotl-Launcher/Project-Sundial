// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;

use sha2::{Digest, Sha256};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::{DataDir, DataPath};

/// Identifies one game attempt without exposing its launcher data path.
#[derive(Debug, Clone)]
pub struct GameMarker {
    root: String,
    attempt: uuid::Uuid,
}

impl GameMarker {
    pub fn new(data: &DataDir, attempt: uuid::Uuid) -> Self {
        Self {
            root: root_prefix(data),
            attempt,
        }
    }

    /// The opaque property carried by the game JVM command line.
    pub fn jvm_argument(&self) -> String {
        format!("{}{}", self.root, self.attempt.simple())
    }
}

/// A new process with a recycled PID must also match the attempt marker and start time.
pub fn process_start(pid: u32, marker: &GameMarker) -> Option<u64> {
    let mut system = System::new().ok()?;
    let id = sysinfo::Pid::from_u32(pid);
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    let process = system.process(id)?;
    let argument = marker.jvm_argument();
    process
        .cmd()
        .iter()
        .any(|arg| arg == argument.as_str())
        .then(|| process.start_time())
}

pub fn helper_parent(pid: u32, executable: &std::path::Path) -> Option<u32> {
    let mut system = System::new().ok()?;
    let id = sysinfo::Pid::from_u32(pid);
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
    );
    let process = system.process(id)?;
    if !std::path::absolute(process.exe()?).ok()?.eq(executable) {
        return None;
    }
    Some(process.parent()?.as_u32())
}

/// Games remain discoverable after their launching desktop session ends.
pub fn workspace_games_running(data: &DataDir) -> io::Result<bool> {
    let prefix = root_prefix(data);
    let mut system = System::new().map_err(io::Error::other)?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    Ok(system.processes().values().any(|process| {
        process
            .cmd()
            .iter()
            .any(|argument| argument.to_string_lossy().starts_with(&prefix))
    }))
}

fn root_prefix(data: &DataDir) -> String {
    let digest = Sha256::digest(data.path(DataPath::Config).as_os_str().as_encoded_bytes());
    let root = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("-Daxolotl.game={root}.")
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/storage/src/game_marker.rs"]
mod tests;
