// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Application artwork and the same complete Lucide catalog used by DesignIcon.

mod catalog;
mod loader;
mod rooms;
pub use catalog::CatalogMark;
pub use gpui_kit::assets::{AllAssets as LauncherAssets, IconName as DesignIcon};
pub use loader::{LoaderMark, loader_mark};
pub use rooms::RoomMark;

#[cfg(test)]
#[path = "../../../tests/frontend/ui/src/asset_source.rs"]
mod tests;
