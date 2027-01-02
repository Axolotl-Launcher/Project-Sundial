// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub fn lab_edge(owner: &str, dependency: &str) -> bool {
    matches!(
        dependency,
        "axlauncher_ui"
            | "axlauncher_core"
            | "axlauncher_i18n"
            | "axlauncher_render"
            | "axlauncher_recipe"
    ) || (owner == "axlauncher_frontend"
        && matches!(dependency, "axlauncher_content_render" | "axlauncher_lab"))
}

pub fn dependency_allowed(owner: &str, name: &str) -> Option<bool> {
    if name == "axlauncher_recipe" {
        return Some(matches!(
            owner,
            "axlauncher_core" | "axlauncher_state" | "axlauncher_lab"
        ));
    }
    if name == "axlauncher_lab_minecraft" {
        return Some(matches!(
            owner,
            "axlauncher_core" | "axlauncher_storage" | "axlauncher_lab" | "axlauncher_recipe"
        ));
    }
    None
}
