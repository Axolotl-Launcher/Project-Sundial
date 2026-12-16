// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Instance rows and their launch actions.

use crate::launches::Launch;
use axlauncher_core::desktop::instance_model::Instance;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::panel) enum RowAction {
    Launch,
    Stop,
}

/// The stored loader kind, or `vanilla` for a game without one.
pub(in crate::panel) fn loader_kind(instance: &Instance) -> &str {
    instance
        .game()
        .and_then(|game| game.loader().map(|loader| loader.kind()))
        .unwrap_or(VANILLA)
}

const VANILLA: &str = "vanilla";

/// The product name a loader kind is spelled with in the user interface.
pub(in crate::panel) fn loader_label(kind: &str) -> String {
    match kind {
        VANILLA => "Vanilla",
        "fabric" => "Fabric",
        "legacy-fabric" => "Legacy Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "optifine" => "OptiFine",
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
