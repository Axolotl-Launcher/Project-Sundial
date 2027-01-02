// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub mod banner_designer;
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
    AccentPreferences, DownloadSource, LauncherLanguage, LoadedSettings, MinecraftRoot,
    MotionPreference, NavigationPosition, NavigationPreferences, SETTINGS_SCHEMA_VERSION,
    SettingsChange, SettingsData, SettingsError, SettingsOrigin, SettingsWrite, SourcePreference,
    ThemeChoice, load_settings, save_settings, try_update_settings, update_settings,
};
