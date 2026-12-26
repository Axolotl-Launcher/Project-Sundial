// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Localized project names, categories and metadata shown in Discover.

use crate::byte_size::byte_size;
use axlauncher_core::desktop::{
    content_catalog::{ProjectKind, ProjectSummary, ReleaseChannel, VersionSummary},
    settings::LauncherLanguage,
};
use axlauncher_ui::{AnyElement, App, DesignIcon, Icon, IntoElement, TagKind, tag};

use crate::i18n::{
    ago::{Ago, now},
    interpolate, language, tr,
};

pub(in crate::discover) fn loader_label(loader: &str) -> &str {
    match loader {
        "cauldron" => "Cauldron",
        "fabric" => "Fabric",
        "legacy-fabric" => "Legacy Fabric",
        "liteloader" => "LiteLoader",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "quilt" => "Quilt",
        "iris" => "Iris",
        "optifine" => "OptiFine",
        _ => loader,
    }
}

/// The project name in the launcher language, when the index knows one.
pub(super) fn primary_name<'a>(project: &'a ProjectSummary, cx: &App) -> &'a str {
    match language(cx) {
        LauncherLanguage::English => project.name_en.as_deref(),
        LauncherLanguage::SimplifiedChinese | LauncherLanguage::TraditionalChinese => {
            project.name_zh.as_deref()
        }
    }
    .unwrap_or(&project.name)
}

/// Category tags shown on one row before the rest are left out.
const MAX_CATEGORIES: usize = 2;

/// Loader slugs Modrinth lists among display categories; the source tag and
/// instance filter already say this.
const LOADERS: [&str; 8] = [
    "fabric",
    "forge",
    "neoforge",
    "quilt",
    "liteloader",
    "rift",
    "iris",
    "optifine",
];

/// Localized category labels in catalog order, skipping loader slugs.
pub(super) fn category_labels(categories: &[String], cx: &App) -> Vec<String> {
    all_category_labels(categories, cx)
        .take(MAX_CATEGORIES)
        .collect()
}

pub(super) fn all_category_labels<'a>(
    categories: &'a [String],
    cx: &'a App,
) -> impl Iterator<Item = String> + 'a {
    categories
        .iter()
        .filter(|category| !LOADERS.contains(&category.as_str()))
        .map(move |category| {
            category_key(category).map_or_else(|| category.clone(), |key| tr(cx, key).to_owned())
        })
}

fn category_key(slug: &str) -> Option<&'static str> {
    Some(match slug {
        "adventure" => "discover.category.adventure",
        "challenging" => "discover.category.challenging",
        "combat" => "discover.category.combat",
        "kitchen-sink" => "discover.category.kitchen-sink",
        "lightweight" => "discover.category.lightweight",
        "multiplayer" => "discover.category.multiplayer",
        "quests" => "discover.category.quests",
        "cursed" => "discover.category.cursed",
        "decoration" => "discover.category.decoration",
        "economy" => "discover.category.economy",
        "equipment" => "discover.category.equipment",
        "food" => "discover.category.food",
        "game-mechanics" => "discover.category.game-mechanics",
        "library" => "discover.category.library",
        "magic" => "discover.category.magic",
        "management" => "discover.category.management",
        "minigame" => "discover.category.minigame",
        "mobs" => "discover.category.mobs",
        "optimization" => "discover.category.optimization",
        "social" => "discover.category.social",
        "storage" => "discover.category.storage",
        "technology" => "discover.category.technology",
        "transportation" => "discover.category.transportation",
        "utility" => "discover.category.utility",
        "worldgen" => "discover.category.worldgen",
        _ => return None,
    })
}

/// A download count in the compact form the catalog rows use, such as 64.2M.
pub(super) fn compact_count(count: u64, cx: &App) -> String {
    let steps: &[(u64, &str)] = match language(cx) {
        LauncherLanguage::English => &[(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "K")],
        LauncherLanguage::SimplifiedChinese | LauncherLanguage::TraditionalChinese => &[
            (100_000_000, tr(cx, "discover.count.hundred-million")),
            (10_000, tr(cx, "discover.count.ten-thousand")),
        ],
    };
    let Some(&(step, suffix)) = steps.iter().find(|(step, _)| count >= *step) else {
        return count.to_string();
    };
    let tenths = count / (step / 10);
    if tenths.is_multiple_of(10) {
        return format!("{}{suffix}", tenths / 10);
    }
    format!("{}.{}{suffix}", tenths / 10, tenths % 10)
}

pub(super) fn kind_label(kind: ProjectKind, cx: &App) -> &'static str {
    let key = match kind {
        ProjectKind::Mod => "discover.kind.mod",
        ProjectKind::Modpack => "discover.kind.modpack",
        ProjectKind::ResourcePack => "discover.kind.resource-pack",
        ProjectKind::Shader => "discover.kind.shader",
        ProjectKind::DataPack => "discover.kind.data-pack",
        ProjectKind::Plugin => "discover.kind.plugin",
        ProjectKind::World => "discover.kind.world",
        ProjectKind::Customization => "discover.kind.customization",
        ProjectKind::AddOn => "discover.kind.add-on",
    };
    tr(cx, key)
}

pub(super) fn kind_icon(kind: ProjectKind) -> Icon {
    Icon::new(match kind {
        ProjectKind::Modpack => DesignIcon::Package,
        ProjectKind::Mod => DesignIcon::Puzzle,
        ProjectKind::ResourcePack => DesignIcon::Layers,
        ProjectKind::Shader => DesignIcon::Sun,
        ProjectKind::DataPack => DesignIcon::FileCode,
        ProjectKind::Plugin
        | ProjectKind::World
        | ProjectKind::Customization
        | ProjectKind::AddOn => DesignIcon::Box,
    })
}

pub(super) fn channel_label(channel: Option<ReleaseChannel>, cx: &App) -> Option<&'static str> {
    Some(tr(
        cx,
        match channel? {
            ReleaseChannel::Release => "discover.channel.release",
            ReleaseChannel::Beta => "discover.channel.beta",
            ReleaseChannel::Alpha => "discover.channel.alpha",
        },
    ))
}

/// A release's name, its channel tag, and its date and primary file size.
pub(super) fn release_card_parts(
    version: &VersionSummary,
    cx: &App,
) -> (String, Option<AnyElement>, String) {
    let channel = channel_label(version.channel, cx).map(|label| {
        let kind = if version.channel == Some(ReleaseChannel::Release) {
            TagKind::Primary
        } else {
            TagKind::Snapshot
        };
        tag("discover-drawer-channel", kind, label, cx).into_any_element()
    });
    let date = version
        .date
        .as_deref()
        .map(|date| date.split_once('T').map_or(date, |(date, _)| date));
    let size = version.primary_file().map(|file| byte_size(file.size()));
    let facts = match (date, size) {
        (Some(date), Some(size)) => format!("{date}  ·  {size}"),
        (Some(date), None) => date.to_owned(),
        (None, Some(size)) => size,
        (None, None) => String::new(),
    };
    (version.number.clone(), channel, facts)
}

pub(super) fn result_stats(
    project: &ProjectSummary,
    cx: &App,
) -> [(DesignIcon, Option<String>); 3] {
    let updated = project
        .updated
        .as_deref()
        .and_then(|date| date.parse::<jiff::Timestamp>().ok())
        .and_then(|date| u64::try_from(date.as_second()).ok())
        .map(|time| update_age(Ago::since(Some(time), now()), cx));
    [
        (
            DesignIcon::Download,
            project.downloads.map(|count| compact_count(count, cx)),
        ),
        (
            DesignIcon::Heart,
            project.follows.map(|count| compact_count(count, cx)),
        ),
        (DesignIcon::Clock, updated),
    ]
}

fn update_age(age: Ago, cx: &App) -> String {
    let (key, count) = match age {
        Ago::Days(days) if days >= 365 => ("discover.ago.years", days / 365),
        Ago::Days(days) if days >= 30 => ("discover.ago.months", days / 30),
        Ago::Days(days) if days >= 7 => ("discover.ago.weeks", days / 7),
        _ => return age.text(cx),
    };
    interpolate(tr(cx, key), &[("count", &count.to_string())])
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/discover/project_labels.rs"]
mod tests;
