// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::events::EventView;
use axlauncher_core::desktop::settings::SettingsCommitted;
use axlauncher_ui::{AnyElement, Context, DesignIcon, Window};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    General,
    Directories,
    Connections,
    Runtime,
    Network,
}

pub(crate) struct SettingsSectionSpec {
    pub(crate) section: SettingsSection,
    pub(crate) id: &'static str,
    pub(crate) title_key: &'static str,
    pub(crate) icon: DesignIcon,
    pub(crate) fields: &'static [&'static str],
    pub(crate) aliases: &'static [&'static str],
}

pub(crate) struct SettingsGroupSpec {
    pub(crate) title_key: &'static str,
    pub(crate) sections: &'static [&'static SettingsSectionSpec],
}

pub(crate) struct FeatureModule<View: 'static> {
    pub(crate) settings_bodies: [fn(&View, &mut Context<'_, View>) -> AnyElement; 5],
    pub(crate) bind: fn(&View, &mut Window, &mut Context<'_, View>),
    pub(crate) apply_commit:
        fn(&mut View, Option<&EventView<SettingsCommitted>>, &mut Window, &mut Context<'_, View>),
}

static GENERAL: SettingsSectionSpec = SettingsSectionSpec {
    section: SettingsSection::General,
    id: "settings.general",
    title_key: "settings.general",
    icon: DesignIcon::Palette,
    fields: &[
        "settings.appearance",
        "settings.navigation.title",
        "settings.navigation.position",
        "settings.navigation.left",
        "settings.navigation.top",
        "settings.navigation.labels",
        "settings.theme",
        "settings.accent",
        "settings.accent.custom",
        "settings.accent.background",
        "settings.accent.classic",
        "settings.accent.atmosphere",
        "settings.accent.hex",
        "settings.motion.label",
        "settings.motion.system",
        "settings.motion.reduced",
        "settings.motion.standard",
        "settings.motion.overridden",
        "settings.languages",
        "settings.theme.dark",
        "settings.theme.light",
        "settings.theme.system",
        "settings.launcher-language.label",
        "settings.game-language.label",
        "settings.game-language.follow",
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

pub(crate) fn settings_groups() -> &'static [SettingsGroupSpec] {
    SETTINGS_GROUPS
}

pub(crate) const fn spec(section: SettingsSection) -> &'static SettingsSectionSpec {
    match section {
        SettingsSection::General => &GENERAL,
        SettingsSection::Directories => &DIRECTORIES,
        SettingsSection::Connections => &CONNECTIONS,
        SettingsSection::Runtime => &RUNTIME,
        SettingsSection::Network => &NETWORK,
    }
}
