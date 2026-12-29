// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Compile-time feature modules and the contributions they register.
//!
//! Cross-module UI contributions (settings sections and their sidebar groups)
//! are declared here as static data and assembled at compile time. Modules are
//! part of the binary: there is no in-process dylib loading or script plugin
//! host, and none is planned for this registry. A third-party extension would
//! have to run out of process or inside an explicitly capability-granted WASM
//! sandbox, because anything loaded into this process would bypass the
//! architecture's driver and adapter boundaries.
//!
//! Today the registry carries settings navigation metadata. Commands, actions
//! and event subscriptions can join the same `FeatureModule` shape as they are
//! extracted from their current owners.

use axlauncher_ui::DesignIcon;

/// A settings section a feature module contributes to the sidebar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    General,
    Directories,
    Connections,
    Runtime,
    Network,
}

/// Everything navigation and search need to know about one settings section.
pub(crate) struct SettingsSectionSpec {
    pub(crate) section: SettingsSection,
    /// Stable button id and debug selector.
    pub(crate) id: &'static str,
    /// Localized title key.
    pub(crate) title_key: &'static str,
    pub(crate) icon: DesignIcon,
    /// Localized keywords searched in addition to the title.
    pub(crate) fields: &'static [&'static str],
    /// Raw aliases searched without localization.
    pub(crate) aliases: &'static [&'static str],
}

/// A collapsible sidebar group of settings sections.
pub(crate) struct SettingsGroupSpec {
    pub(crate) title_key: &'static str,
    pub(crate) sections: &'static [&'static SettingsSectionSpec],
}

/// A feature module registered at compile time.
pub(crate) struct FeatureModule {
    pub(crate) id: &'static str,
    pub(crate) settings_groups: &'static [SettingsGroupSpec],
}

static GENERAL: SettingsSectionSpec = SettingsSectionSpec {
    section: SettingsSection::General,
    id: "settings.general",
    title_key: "settings.general",
    icon: DesignIcon::Palette,
    fields: &[
        "settings.appearance",
        "settings.theme",
        "settings.languages",
        "settings.theme.dark",
        "settings.theme.light",
        "settings.launcher-language.label",
        "settings.game-language.label",
    ],
    aliases: &[],
};

static DIRECTORIES: SettingsSectionSpec = SettingsSectionSpec {
    section: SettingsSection::Directories,
    id: "settings.directories",
    title_key: "settings.directories",
    icon: DesignIcon::Folder,
    fields: &["settings.workspace.label", "settings.minecraft-roots.title"],
    aliases: &[],
};

static CONNECTIONS: SettingsSectionSpec = SettingsSectionSpec {
    section: SettingsSection::Connections,
    id: "connections.title",
    title_key: "connections.title",
    icon: DesignIcon::UserRound,
    fields: &["connections.sakura", "connections.shimu"],
    aliases: &[
        "account",
        "账户",
        "帳戶",
        "賬戶",
        "sakurafrp",
        "shimu space",
        "拾木空间",
        "拾木空間",
        "樱花内网穿透",
        "櫻花內網穿透",
    ],
};

static RUNTIME: SettingsSectionSpec = SettingsSectionSpec {
    section: SettingsSection::Runtime,
    id: "instance-settings.runtime",
    title_key: "settings.runtime",
    icon: DesignIcon::Coffee,
    fields: &[
        "instance-settings.runtime",
        "settings.memory.title",
        "settings.memory.configure",
        "settings.memory.editor.maximum",
        "settings.java.add",
        "settings.java.detect",
    ],
    aliases: &[],
};

static NETWORK: SettingsSectionSpec = SettingsSectionSpec {
    section: SettingsSection::Network,
    id: "settings.network",
    title_key: "settings.network",
    icon: DesignIcon::Download,
    fields: &[
        "settings.downloads.title",
        "settings.downloads.connections",
        "settings.downloads.speed",
        "settings.sources.title",
        "settings.sources.metadata",
        "settings.sources.files",
        "settings.sources.maven",
        "settings.sources.content",
        "settings.sources.doh.label",
        "settings.sources.fallen-proxy.label",
        "settings.sources.mirror",
        "settings.sources.official",
    ],
    aliases: &[],
};

const SETTINGS_GROUPS: &[SettingsGroupSpec] = &[
    SettingsGroupSpec {
        title_key: "settings.launcher",
        sections: &[&GENERAL, &DIRECTORIES, &CONNECTIONS],
    },
    SettingsGroupSpec {
        title_key: "settings.game",
        sections: &[&RUNTIME, &NETWORK],
    },
];

/// Every feature module compiled into the launcher.
pub(crate) const MODULES: &[FeatureModule] = &[FeatureModule {
    id: "settings",
    settings_groups: SETTINGS_GROUPS,
}];

/// The registered feature module with the given id.
pub(crate) fn module(id: &str) -> &'static FeatureModule {
    MODULES
        .iter()
        .find(|module| module.id == id)
        .expect("registered feature module")
}

/// The settings sidebar groups, in display order.
pub(crate) fn settings_groups() -> &'static [SettingsGroupSpec] {
    module("settings").settings_groups
}

/// The registered metadata for one settings section.
pub(crate) const fn spec(section: SettingsSection) -> &'static SettingsSectionSpec {
    match section {
        SettingsSection::General => &GENERAL,
        SettingsSection::Directories => &DIRECTORIES,
        SettingsSection::Connections => &CONNECTIONS,
        SettingsSection::Runtime => &RUNTIME,
        SettingsSection::Network => &NETWORK,
    }
}
