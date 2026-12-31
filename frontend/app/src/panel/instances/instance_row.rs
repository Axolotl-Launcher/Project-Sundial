// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::launches::Launch;
use axlauncher_core::desktop::instance_model::Instance;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::panel) enum RowAction {
    Launch,
    Stop,
}

pub(in crate::panel) fn loader_kind(instance: &Instance) -> &str {
    instance
        .game()
        .and_then(|game| game.loader().map(|loader| loader.kind()))
        .unwrap_or(VANILLA)
}

const VANILLA: &str = "vanilla";

pub(in crate::panel) fn loader_label(kind: &str) -> String {
    match kind {
        VANILLA => "Vanilla",
        "fabric" => "Fabric",
        "legacy-fabric" => "Legacy Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "optifine" => "OptiFine",
        "optifabric" => "OptiFabric",
        "fabric-api" => "Fabric API",
        other => other,
    }
    .to_owned()
}

pub(super) fn launch_action(launch: Option<&Launch>) -> RowAction {
    match launch {
        Some(status) if status.is_active() => RowAction::Stop,
        _ => RowAction::Launch,
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/instances/instance_row.rs"]
mod tests;
