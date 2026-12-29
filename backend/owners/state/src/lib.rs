// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Application state and persistence.
//!
//! Every document this crate owns carries `schema_version`. A version this
//! build does not write is left untouched and read-only: converting another
//! format belongs to a separate tool (see AGENTS.md), and a newer build's data
//! must not be damaged by an older one.

mod document;
pub mod javas;
pub mod locations;
#[path = "settings/minecraft_root.rs"]
mod minecraft_root;
pub mod profile;
pub mod recipe_generator;
pub mod schematics;
pub mod seed_map;
mod settings;
mod settings_data;
#[cfg(test)]
#[path = "../../../../tests/backend/owners/state/src/test_support.rs"]
mod test_support;

pub use settings::{
    DownloadSource, LauncherLanguage, LoadedSettings, MinecraftRoot, SETTINGS_SCHEMA_VERSION,
    SettingsChange, SettingsData, SettingsError, SettingsOrigin, SettingsWrite, SourcePreference,
    ThemeChoice, load_settings, save_settings, try_update_settings, update_settings,
};
