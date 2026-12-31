// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::launches::Launch;
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{Div, div, h_flex};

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

pub(in crate::panel) fn loader_row(kind: &str, build: Option<&str>) -> Div {
    let label = loader_label(kind);
    let value = build.map_or_else(|| label.clone(), str::to_owned);
    h_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .justify_between()
        .child(div().text_sm().min_w_0().flex_1().child(label))
        .child(div().text_sm().flex_shrink_0().child(value))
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
