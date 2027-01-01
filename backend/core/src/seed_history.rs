// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::data::DataRoot;
pub use axlauncher_state::seed_map::{
    Completed, HISTORY_LIMIT, SavedMarker, SeedEntry, SeedHistory, SeedHistoryError, SeedSource,
};

pub fn load(root: &DataRoot) -> Result<SeedHistory, SeedHistoryError> {
    axlauncher_state::seed_map::load(&root.0)
}

pub fn update(
    root: &DataRoot,
    edit: impl FnOnce(&mut SeedHistory),
) -> Result<SeedHistory, SeedHistoryError> {
    axlauncher_state::seed_map::update(&root.0, edit).map(|((), history)| history)
}
