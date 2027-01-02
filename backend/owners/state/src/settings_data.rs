// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU32, NonZeroU64};

use axlauncher_domain::memory::MemoryAllocation;
use axlauncher_mode::MotionPreference;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::document;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NavigationPosition {
    Left,
    #[default]
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct NavigationPreferences {
    pub position: NavigationPosition,
    pub show_labels: bool,
}

impl Default for NavigationPreferences {
    fn default() -> Self {
        Self {
            position: NavigationPosition::default(),
            show_labels: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum NavigationPositionPreference {
    Known(NavigationPosition),
    Unknown(Value),
}

impl Default for NavigationPositionPreference {
    fn default() -> Self {
        Self::Known(NavigationPosition::default())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct NavigationDocument {
    #[serde(default)]
    position: NavigationPositionPreference,
    #[serde(default = "default_show_labels")]
    show_labels: bool,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

impl Default for NavigationDocument {
    fn default() -> Self {
        Self {
            position: NavigationPositionPreference::default(),
            show_labels: default_show_labels(),
            extra: BTreeMap::new(),
        }
    }
}

impl NavigationDocument {
    fn preferences(&self) -> NavigationPreferences {
        NavigationPreferences {
            position: match self.position {
                NavigationPositionPreference::Known(position) => position,
                NavigationPositionPreference::Unknown(_) => NavigationPosition::default(),
            },
            show_labels: self.show_labels,
        }
    }

    fn apply(&mut self, preferences: NavigationPreferences) {
        let preserves_unknown = matches!(self.position, NavigationPositionPreference::Unknown(_))
            && preferences.position == NavigationPosition::default();
        if !preserves_unknown {
            self.position = NavigationPositionPreference::Known(preferences.position);
        }
        self.show_labels = preferences.show_labels;
    }
}

const fn default_show_labels() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourcePreference {
    #[default]
    Auto,
    OfficialOnly,
    MirrorPreferred,
}

#[derive(Debug, Clone, Copy)]
pub enum DownloadSource {
    MinecraftMetadata,
    MinecraftFiles,
    MavenCentral,
    ContentFiles,
}

#[derive(Debug, Clone)]
pub enum SettingsChange {
    Home(axlauncher_domain::home::Preferences),
    InstanceFavorite(String, bool),
    Theme(ThemeChoice),
    Navigation(NavigationPreferences),
    MotionPreference(MotionPreference),
    LauncherLanguage(LauncherLanguage),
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
    #[serde(default, deserialize_with = "document::read_preference")]
    navigation: NavigationDocument,
    #[serde(default, deserialize_with = "document::read_preference")]
    motion_preference: MotionPreference,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    favorite_instances: BTreeSet<String>,
    #[serde(default, deserialize_with = "document::read_preference")]
    home: axlauncher_domain::home::Preferences,
    #[serde(default)]
    launcher_language: LauncherLanguagePreference,
    #[serde(
        default = "default_download_connections",
        deserialize_with = "read_download_connections"
    )]
    download_connections: NonZeroU32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    download_speed_limit: Option<NonZeroU64>,
    #[serde(default)]
    minecraft_metadata_source: SourcePreference,
    #[serde(default)]
    minecraft_file_source: SourcePreference,
    #[serde(default)]
    maven_central_source: SourcePreference,
    #[serde(default)]
    content_file_source: SourcePreference,
    #[serde(default)]
    use_fallen_proxy: bool,
    #[serde(default = "default_use_doh")]
    use_doh: bool,
    #[serde(flatten, default)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LauncherLanguage {
    #[default]
    #[serde(rename = "en-US")]
    English,
    #[serde(rename = "zh-CN")]
    SimplifiedChinese,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum LauncherLanguagePreference {
    Known(LauncherLanguage),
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

    pub fn is_favorite(&self, key: &str) -> bool {
        self.favorite_instances.contains(key)
    }

    pub const fn theme(&self) -> ThemeChoice {
        self.theme
    }

    // no-trace: Copies the navigation preferences from the in-memory settings document.
    pub fn navigation(&self) -> NavigationPreferences {
        self.navigation.preferences()
    }

    // no-trace: pure preference accessor on parsed settings data.
    pub const fn motion_preference(&self) -> MotionPreference {
        self.motion_preference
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

    // no-trace: The settings.commit span covers this in-memory mutation of the prepared document.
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
            SettingsChange::Navigation(preferences) => self.navigation.apply(preferences),
            SettingsChange::MotionPreference(preference) => self.motion_preference = preference,
            SettingsChange::LauncherLanguage(language) => {
                self.launcher_language = LauncherLanguagePreference::Known(language);
            }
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

const fn default_use_doh() -> bool {
    true
}

fn read_download_connections<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<NonZeroU32, D::Error> {
    Ok(NonZeroU32::new(u32::deserialize(value)?).unwrap_or_else(default_download_connections))
}

const DEFAULT_DOWNLOAD_CONNECTIONS: u32 = 256;
fn default_download_connections() -> NonZeroU32 {
    NonZeroU32::new(DEFAULT_DOWNLOAD_CONNECTIONS).unwrap_or(NonZeroU32::MIN)
}

impl Default for SettingsData {
    fn default() -> Self {
        Self {
            memory: MemoryAllocation::default(),
            theme: ThemeChoice::default(),
            navigation: NavigationDocument::default(),
            motion_preference: MotionPreference::default(),
            launcher_language: LauncherLanguagePreference::default(),
            download_connections: default_download_connections(),
            download_speed_limit: None,
            minecraft_metadata_source: SourcePreference::default(),
            minecraft_file_source: SourcePreference::default(),
            maven_central_source: SourcePreference::default(),
            content_file_source: SourcePreference::default(),
            use_fallen_proxy: false,
            use_doh: default_use_doh(),
            favorite_instances: BTreeSet::new(),
            home: axlauncher_domain::home::Preferences::default(),
            extra: BTreeMap::new(),
        }
    }
}
