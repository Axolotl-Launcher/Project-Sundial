// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU32, NonZeroU64};

use axlauncher_domain::home::{Preferences, Server, Widget};
use axlauncher_domain::memory::MemoryAllocation;
use axlauncher_mode::MotionPreference;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::settings_patch::{Patch, Setting, preferences, store};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
    System,
}

const DEFAULT_ACCENT_RGB: [u8; 3] = [218, 37, 118];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccentPreferences {
    pub rgb: [u8; 3],
    pub atmosphere: bool,
}

impl Default for AccentPreferences {
    fn default() -> Self {
        Self {
            rgb: DEFAULT_ACCENT_RGB,
            atmosphere: false,
        }
    }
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
pub enum HomeEdit {
    Widgets(Vec<Widget>),
    Servers(BTreeMap<String, Vec<Server>>),
    Challenge(usize),
}

#[derive(Debug, Clone, Copy)]
pub enum AccentEdit {
    Rgb([u8; 3]),
    Atmosphere(bool),
    Reset,
}

#[derive(Debug, Clone, Copy)]
pub enum NavigationEdit {
    Position(NavigationPosition),
    ShowLabels(bool),
}

#[derive(Debug, Clone)]
pub enum SettingsChange {
    Home(HomeEdit),
    InstanceFavorite(String, bool),
    Theme(ThemeChoice),
    Accent(AccentEdit),
    Navigation(NavigationEdit),
    MotionPreference(MotionPreference),
    LauncherLanguage(LauncherLanguage),
    DownloadSource(DownloadSource, SourcePreference),
    FallenProxy(bool),
    Doh(bool),
    DownloadConnections(NonZeroU32),
    DownloadSpeedLimit(Option<NonZeroU64>),
}

#[derive(Debug, Clone, PartialEq)]
struct HomeSettings {
    widgets: Setting<Vec<Widget>>,
    servers: Setting<BTreeMap<String, Vec<Server>>>,
    challenge: Setting<usize>,
}

#[derive(Debug, Clone, PartialEq)]
struct AccentSettings {
    rgb: Setting<[u8; 3]>,
    atmosphere: Setting<bool>,
}

impl Default for AccentSettings {
    fn default() -> Self {
        let accent = AccentPreferences::default();
        Self {
            rgb: Setting::new(accent.rgb),
            atmosphere: Setting::new(accent.atmosphere),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct NavigationSettings {
    position: Setting<NavigationPosition>,
    show_labels: Setting<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsData {
    memory: Setting<MemoryAllocation>,
    theme: Setting<ThemeChoice>,
    accent: AccentSettings,
    navigation: NavigationSettings,
    motion_preference: Setting<MotionPreference>,
    favorite_instances: Setting<BTreeSet<String>>,
    home: HomeSettings,
    launcher_language: Setting<LauncherLanguage>,
    download_connections: Setting<NonZeroU32>,
    download_speed_limit: Setting<Option<NonZeroU64>>,
    minecraft_metadata_source: Setting<SourcePreference>,
    minecraft_file_source: Setting<SourcePreference>,
    maven_central_source: Setting<SourcePreference>,
    content_file_source: Setting<SourcePreference>,
    use_fallen_proxy: Setting<bool>,
    use_doh: Setting<bool>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LauncherLanguage {
    #[default]
    #[serde(rename = "en-US")]
    English,
    #[serde(rename = "zh-CN")]
    SimplifiedChinese,
}

impl SettingsData {
    // no-trace: Copies the resolved locale from the in-memory settings snapshot.
    pub const fn launcher_language(&self) -> LauncherLanguage {
        *self.launcher_language.get()
    }

    // no-trace: Copies the resolved heap preference without I/O.
    pub const fn memory(&self) -> MemoryAllocation {
        *self.memory.get()
    }

    // no-trace: The settings.commit span covers the in-memory heap comparison and replacement.
    pub fn replace_memory_if_current(
        &mut self,
        expected: MemoryAllocation,
        memory: MemoryAllocation,
    ) -> bool {
        if *self.memory.get() != expected {
            return false;
        }
        self.memory = Setting::new(memory);
        true
    }

    // no-trace: Copies resolved Home preferences from the in-memory settings snapshot.
    pub fn home(&self) -> axlauncher_domain::home::Preferences {
        Preferences {
            widgets: self.home.widgets.get().clone(),
            servers: self.home.servers.get().clone(),
            challenge: *self.home.challenge.get(),
        }
    }

    // no-trace: Borrows the cached server list for one instance without network or disk access.
    pub fn pinned_servers(&self, key: &str) -> &[axlauncher_domain::home::Server] {
        self.home.servers.entries(key)
    }

    // no-trace: Looks up an instance key in the cached favorites set.
    pub fn is_favorite(&self, key: &str) -> bool {
        self.favorite_instances.contains(key)
    }

    // no-trace: Copies the resolved theme choice without I/O.
    pub const fn theme(&self) -> ThemeChoice {
        *self.theme.get()
    }

    // no-trace: Reads the parsed accent preference without dispatch or I/O.
    pub const fn accent(&self) -> AccentPreferences {
        AccentPreferences {
            rgb: *self.accent.rgb.get(),
            atmosphere: *self.accent.atmosphere.get(),
        }
    }

    // no-trace: Compares local accent values and override validity without reading storage.
    pub fn accent_needs_reset(&self) -> bool {
        self.accent != AccentSettings::default()
    }

    // no-trace: Copies the navigation preferences from the in-memory settings document.
    pub const fn navigation(&self) -> NavigationPreferences {
        NavigationPreferences {
            position: *self.navigation.position.get(),
            show_labels: *self.navigation.show_labels.get(),
        }
    }

    // no-trace: pure preference accessor on parsed settings data.
    pub const fn motion_preference(&self) -> MotionPreference {
        *self.motion_preference.get()
    }

    // no-trace: Copies the resolved limits without dispatching a download.
    pub const fn download_limits(&self) -> (NonZeroU32, Option<NonZeroU64>) {
        (
            *self.download_connections.get(),
            *self.download_speed_limit.get(),
        )
    }

    // no-trace: Selects a source preference from the snapshot without network access.
    pub const fn download_source(&self, source: DownloadSource) -> SourcePreference {
        match source {
            DownloadSource::MinecraftMetadata => *self.minecraft_metadata_source.get(),
            DownloadSource::MinecraftFiles => *self.minecraft_file_source.get(),
            DownloadSource::MavenCentral => *self.maven_central_source.get(),
            DownloadSource::ContentFiles => *self.content_file_source.get(),
        }
    }

    // no-trace: Reads the cached proxy switch without changing the transport.
    pub const fn use_fallen_proxy(&self) -> bool {
        *self.use_fallen_proxy.get()
    }

    // no-trace: Reads the cached DNS switch without resolving any host.
    pub const fn use_doh(&self) -> bool {
        *self.use_doh.get()
    }

    // no-trace: The settings.commit span covers this in-memory mutation of the prepared document.
    pub fn apply_change(&mut self, change: SettingsChange) -> bool {
        match change {
            SettingsChange::InstanceFavorite(key, enabled) => {
                self.favorite_instances.set_member(key, enabled);
            }
            SettingsChange::Home(edit) => match edit {
                HomeEdit::Widgets(value) => self.home.widgets = Setting::new(value),
                HomeEdit::Servers(value) => self.home.servers = Setting::new(value),
                HomeEdit::Challenge(value) => self.home.challenge = Setting::new(value),
            },
            SettingsChange::Theme(theme) => self.theme = Setting::new(theme),
            SettingsChange::Accent(edit) => match edit {
                AccentEdit::Rgb(value) => self.accent.rgb = Setting::new(value),
                AccentEdit::Atmosphere(value) => self.accent.atmosphere = Setting::new(value),
                AccentEdit::Reset => self.accent = AccentSettings::default(),
            },
            SettingsChange::Navigation(edit) => match edit {
                NavigationEdit::Position(value) => self.navigation.position = Setting::new(value),
                NavigationEdit::ShowLabels(value) => {
                    self.navigation.show_labels = Setting::new(value)
                }
            },
            SettingsChange::MotionPreference(preference) => {
                self.motion_preference = Setting::new(preference)
            }
            SettingsChange::LauncherLanguage(language) => {
                self.launcher_language = Setting::new(language);
            }
            SettingsChange::DownloadSource(source, preference) => {
                self.set_download_source(source, preference);
            }
            SettingsChange::FallenProxy(enabled) => self.use_fallen_proxy = Setting::new(enabled),
            SettingsChange::Doh(enabled) => self.use_doh = Setting::new(enabled),
            SettingsChange::DownloadConnections(maximum) => {
                self.download_connections = Setting::new(maximum)
            }
            SettingsChange::DownloadSpeedLimit(value) => {
                self.download_speed_limit = Setting::new(value)
            }
        }
        true
    }

    fn set_download_source(&mut self, source: DownloadSource, preference: SourcePreference) {
        match source {
            DownloadSource::MinecraftMetadata => {
                self.minecraft_metadata_source = Setting::new(preference)
            }
            DownloadSource::MinecraftFiles => self.minecraft_file_source = Setting::new(preference),
            DownloadSource::MavenCentral => self.maven_central_source = Setting::new(preference),
            DownloadSource::ContentFiles => self.content_file_source = Setting::new(preference),
        }
    }
}

const fn default_use_doh() -> bool {
    true
}

const DEFAULT_DOWNLOAD_CONNECTIONS: u32 = 256;
fn default_download_connections() -> NonZeroU32 {
    NonZeroU32::new(DEFAULT_DOWNLOAD_CONNECTIONS).unwrap_or(NonZeroU32::MIN)
}

impl Default for SettingsData {
    fn default() -> Self {
        let navigation = NavigationPreferences::default();
        let home = Preferences::default();
        Self {
            memory: Setting::new(MemoryAllocation::default()),
            theme: Setting::new(ThemeChoice::default()),
            accent: AccentSettings::default(),
            navigation: NavigationSettings {
                position: Setting::new(navigation.position),
                show_labels: Setting::new(navigation.show_labels),
            },
            motion_preference: Setting::new(MotionPreference::default()),
            launcher_language: Setting::new(LauncherLanguage::default()),
            download_connections: Setting::new(default_download_connections()),
            download_speed_limit: Setting::new(None),
            minecraft_metadata_source: Setting::new(SourcePreference::default()),
            minecraft_file_source: Setting::new(SourcePreference::default()),
            maven_central_source: Setting::new(SourcePreference::default()),
            content_file_source: Setting::new(SourcePreference::default()),
            use_fallen_proxy: Setting::new(false),
            use_doh: Setting::new(default_use_doh()),
            favorite_instances: Setting::new(BTreeSet::new()),
            home: HomeSettings {
                widgets: Setting::new(home.widgets),
                servers: Setting::new(home.servers),
                challenge: Setting::new(home.challenge),
            },
        }
    }
}

preferences!(
    memory, theme, motion_preference, favorite_instances, launcher_language,
    download_connections, download_speed_limit, minecraft_metadata_source,
    minecraft_file_source, maven_central_source, content_file_source, use_fallen_proxy, use_doh;
    accent { rgb, atmosphere },
    navigation { position, show_labels },
    home { widgets, servers, challenge },
);
