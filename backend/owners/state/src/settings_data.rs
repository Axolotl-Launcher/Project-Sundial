// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The launcher preferences stored in the settings document.

use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU32, NonZeroU64};

use axlauncher_domain::memory::MemoryAllocation;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::document;

/// Which palette the user prefers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
}

/// Where a download source prefers to fetch from.
///
/// `Auto` keeps unverified installation inputs on official sources.
/// `OfficialOnly` disables mirrors, and `MirrorPreferred` trusts a configured
/// mirror for the selected category.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourcePreference {
    #[default]
    Auto,
    OfficialOnly,
    MirrorPreferred,
}

/// A class of downloads with a configurable source.
#[derive(Debug, Clone, Copy)]
pub enum DownloadSource {
    MinecraftMetadata,
    MinecraftFiles,
    MavenCentral,
    ContentFiles,
}

/// Group membership is keyed by instance identity and screenshot name, never absolute paths.
#[derive(Debug, Clone)]
pub enum ScreenshotGroupEdit {
    Create(String, BTreeSet<String>),
    Add(String, BTreeSet<String>),
    Remove(String, BTreeSet<String>),
    Rename { from: String, to: String },
    Delete(String),
}

/// A single preference change that leaves other settings untouched.
#[derive(Debug, Clone)]
pub enum SettingsChange {
    Home(axlauncher_domain::home::Preferences),
    InstanceFavorite(String, bool),
    Theme(ThemeChoice),
    LauncherLanguage(LauncherLanguage),
    DefaultGameLanguage(String),
    DownloadSource(DownloadSource, SourcePreference),
    FallenProxy(bool),
    Doh(bool),
    DownloadConnections(NonZeroU32),
    DownloadSpeedLimit(Option<NonZeroU64>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsData {
    #[serde(default, deserialize_with = "document::read_preference")]
    memory: MemoryAllocation,
    #[serde(default)]
    theme: ThemeChoice,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    favorite_instances: BTreeSet<String>,
    #[serde(
        default,
        deserialize_with = "document::read_preference",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    screenshot_groups: BTreeMap<String, BTreeSet<String>>,
    #[serde(default, deserialize_with = "document::read_preference")]
    home: axlauncher_domain::home::Preferences,
    /// The language of the launcher interface.
    #[serde(default)]
    launcher_language: LauncherLanguagePreference,
    /// The initial Minecraft language, with an empty value following the launcher.
    #[serde(default)]
    default_game_language: String,
    /// Maximum active connections across the shared engine.
    #[serde(
        default = "default_download_connections",
        deserialize_with = "read_download_connections"
    )]
    download_connections: NonZeroU32,
    /// Shared transfer cap in bytes per second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    download_speed_limit: Option<NonZeroU64>,
    /// Where the game's metadata comes from.
    #[serde(default)]
    minecraft_metadata_source: SourcePreference,
    /// Where the game's files come from.
    #[serde(default)]
    minecraft_file_source: SourcePreference,
    /// Where artifacts and metadata from Maven Central come from.
    #[serde(default)]
    maven_central_source: SourcePreference,
    #[serde(default)]
    content_file_source: SourcePreference,
    /// Whether to forward Microsoft-account Minecraft services through Fallen-Proxy.
    #[serde(default)]
    use_fallen_proxy: bool,
    /// Whether direct connections resolve public names through DNS over HTTPS.
    #[serde(default = "default_use_doh")]
    use_doh: bool,
    /// Preserve unrecognized preferences across edits by different builds.
    #[serde(flatten, default)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// A language supported by the launcher interface.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LauncherLanguage {
    #[default]
    #[serde(rename = "en-US")]
    English,
    #[serde(rename = "zh-CN")]
    SimplifiedChinese,
    #[serde(rename = "zh-TW")]
    TraditionalChinese,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum LauncherLanguagePreference {
    Known(LauncherLanguage),
    // Keep an unsupported value on disk without using it for the interface.
    Unknown(Value),
}

impl Default for LauncherLanguagePreference {
    fn default() -> Self {
        Self::Known(LauncherLanguage::default())
    }
}

impl SettingsData {
    pub fn launcher_language(&self) -> LauncherLanguage {
        match self.launcher_language {
            LauncherLanguagePreference::Known(language) => language,
            LauncherLanguagePreference::Unknown(_) => LauncherLanguage::default(),
        }
    }

    pub const fn memory(&self) -> MemoryAllocation {
        self.memory
    }

    /// Applies the validated memory choice only if the snapshot still matches.
    pub fn replace_memory_if_current(
        &mut self,
        expected: MemoryAllocation,
        memory: MemoryAllocation,
    ) -> bool {
        if self.memory != expected {
            return false;
        }
        self.memory = memory;
        true
    }

    pub fn home(&self) -> axlauncher_domain::home::Preferences {
        self.home.clone()
    }

    pub fn pinned_servers(&self, key: &str) -> &[axlauncher_domain::home::Server] {
        self.home.servers.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn screenshot_group_names(&self) -> impl Iterator<Item = &str> {
        self.screenshot_groups.keys().map(String::as_str)
    }

    pub fn screenshot_members(&self, name: &str) -> Option<&BTreeSet<String>> {
        self.screenshot_groups.get(name)
    }

    /// Reject invalid or stale targets against the current settings under the write lock.
    pub fn edit_screenshot_group(&mut self, edit: ScreenshotGroupEdit) -> Option<()> {
        let groups = &mut self.screenshot_groups;
        match edit {
            ScreenshotGroupEdit::Create(name, keys) => {
                available_group(groups, &name)?;
                groups.insert(name, keys);
            }
            ScreenshotGroupEdit::Add(name, keys) => groups.get_mut(&name)?.extend(keys),
            ScreenshotGroupEdit::Remove(name, keys) => {
                groups.get_mut(&name)?.retain(|key| !keys.contains(key));
            }
            ScreenshotGroupEdit::Rename { from, to } => {
                available_group(groups, &to)?;
                let members = groups.remove(&from)?;
                groups.insert(to, members);
            }
            ScreenshotGroupEdit::Delete(name) => {
                groups.remove(&name)?;
            }
        }
        Some(())
    }

    pub fn is_favorite(&self, key: &str) -> bool {
        self.favorite_instances.contains(key)
    }

    pub const fn theme(&self) -> ThemeChoice {
        self.theme
    }
    pub fn default_game_language(&self) -> &str {
        &self.default_game_language
    }

    pub const fn download_limits(&self) -> (NonZeroU32, Option<NonZeroU64>) {
        (self.download_connections, self.download_speed_limit)
    }

    pub const fn download_source(&self, source: DownloadSource) -> SourcePreference {
        match source {
            DownloadSource::MinecraftMetadata => self.minecraft_metadata_source,
            DownloadSource::MinecraftFiles => self.minecraft_file_source,
            DownloadSource::MavenCentral => self.maven_central_source,
            DownloadSource::ContentFiles => self.content_file_source,
        }
    }

    pub const fn use_fallen_proxy(&self) -> bool {
        self.use_fallen_proxy
    }

    pub const fn use_doh(&self) -> bool {
        self.use_doh
    }

    /// Applies a preference without replacing unrelated values in the snapshot.
    pub fn apply_change(&mut self, change: SettingsChange) -> bool {
        match change {
            SettingsChange::InstanceFavorite(key, true) => {
                self.favorite_instances.insert(key);
            }
            SettingsChange::InstanceFavorite(key, false) => {
                self.favorite_instances.remove(&key);
            }
            SettingsChange::Home(value) => self.home = value,
            SettingsChange::Theme(theme) => self.theme = theme,
            SettingsChange::LauncherLanguage(language) => {
                self.launcher_language = LauncherLanguagePreference::Known(language);
            }
            SettingsChange::DefaultGameLanguage(language) => self.default_game_language = language,
            SettingsChange::DownloadSource(source, preference) => {
                self.set_download_source(source, preference);
            }
            SettingsChange::FallenProxy(enabled) => self.use_fallen_proxy = enabled,
            SettingsChange::Doh(enabled) => self.use_doh = enabled,
            SettingsChange::DownloadConnections(maximum) => self.download_connections = maximum,
            SettingsChange::DownloadSpeedLimit(value) => self.download_speed_limit = value,
        }
        true
    }

    fn set_download_source(&mut self, source: DownloadSource, preference: SourcePreference) {
        match source {
            DownloadSource::MinecraftMetadata => self.minecraft_metadata_source = preference,
            DownloadSource::MinecraftFiles => self.minecraft_file_source = preference,
            DownloadSource::MavenCentral => self.maven_central_source = preference,
            DownloadSource::ContentFiles => self.content_file_source = preference,
        }
    }
}

fn available_group(groups: &BTreeMap<String, BTreeSet<String>>, name: &str) -> Option<()> {
    (!name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 64
        && !name.chars().any(char::is_control)
        && !groups.contains_key(name))
    .then_some(())
}

const fn default_use_doh() -> bool {
    true
}

fn read_download_connections<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<NonZeroU32, D::Error> {
    Ok(NonZeroU32::new(u32::deserialize(value)?).unwrap_or_else(default_download_connections))
}

fn default_download_connections() -> NonZeroU32 {
    NonZeroU32::new(256).unwrap_or(NonZeroU32::MIN)
}

impl Default for SettingsData {
    fn default() -> Self {
        Self {
            memory: MemoryAllocation::default(),
            theme: ThemeChoice::default(),
            launcher_language: LauncherLanguagePreference::default(),
            default_game_language: String::new(),
            download_connections: default_download_connections(),
            download_speed_limit: None,
            minecraft_metadata_source: SourcePreference::default(),
            minecraft_file_source: SourcePreference::default(),
            maven_central_source: SourcePreference::default(),
            content_file_source: SourcePreference::default(),
            use_fallen_proxy: false,
            use_doh: default_use_doh(),
            favorite_instances: BTreeSet::new(),
            screenshot_groups: BTreeMap::new(),
            home: axlauncher_domain::home::Preferences::default(),
            extra: BTreeMap::new(),
        }
    }
}
