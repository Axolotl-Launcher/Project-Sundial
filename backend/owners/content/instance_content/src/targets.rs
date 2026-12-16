// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_content_index::{Channel, Target, VersionRecord};
use axlauncher_domain::{ResourceKind, content::Platform};
use axlauncher_spi::curseforge::ModLoaderType;
use axlauncher_spi::modrinth::{UpdateFilters, VersionType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameTarget {
    pub minecraft: String,
    pub loader: Option<String>,
}

pub const IRIS: &str = "iris";
pub const OPTIFINE: &str = "optifine";
const RESOURCE_PACK_LOADER: &str = "minecraft";
const DATA_PACK_LOADER: &str = "datapack";

/// Catalog compatibility for a downloadable instance resource.
pub fn for_kind(game: &GameTarget, kind: ResourceKind, shaders: &[&str]) -> Option<Target> {
    let loaders = match kind {
        ResourceKind::Mod => return target(game),
        ResourceKind::ResourcePack => &[RESOURCE_PACK_LOADER],
        ResourceKind::DataPack => &[DATA_PACK_LOADER],
        ResourceKind::ShaderPack if !shaders.is_empty() => shaders,
        _ => return None,
    };
    Some(Target::new(
        loaders.iter().map(ToString::to_string).collect(),
        game.minecraft.clone(),
        Channel::Release,
    ))
}

#[axlauncher_attributes::compat_scope]
pub fn target(game: &GameTarget) -> Option<Target> {
    let kind = game.loader.as_deref()?.trim().to_ascii_lowercase();
    let loaders: &[&str] = match kind.as_str() {
        "fabric" => &["fabric"],
        "quilt" => &["quilt", "fabric"],
        "forge" => &["forge"],
        #[compat(
            reason = "Include Forge mods for NeoForge 1.20.1 transitional binary compatibility",
            remove_when = "NeoForge 1.20.1 cross-loading of Forge mods is no longer supported"
        )]
        "neoforge" if game.minecraft == "1.20.1" => &["neoforge", "forge"],
        "neoforge" => &["neoforge"],
        "legacy-fabric" => &["legacy-fabric"],
        _ => return None,
    };
    Some(Target::new(
        loaders.iter().map(ToString::to_string).collect(),
        game.minecraft.clone(),
        Channel::Release,
    ))
}

pub fn modrinth(target: &Target) -> UpdateFilters {
    let channels = match target.channel() {
        Channel::Release => vec![VersionType::Release],
        Channel::Beta => vec![VersionType::Release, VersionType::Beta],
        Channel::Alpha => vec![VersionType::Release, VersionType::Beta, VersionType::Alpha],
    };
    UpdateFilters {
        game_versions: Some(vec![target.minecraft().to_owned()]),
        loaders: Some(target.loaders().to_vec()),
        version_types: Some(channels),
    }
}

pub fn curseforge(target: &Target) -> Vec<ModLoaderType> {
    target
        .loaders()
        .iter()
        .filter_map(|loader| match loader.as_str() {
            "forge" => Some(ModLoaderType::Forge),
            "fabric" => Some(ModLoaderType::Fabric),
            "quilt" => Some(ModLoaderType::Quilt),
            "neoforge" => Some(ModLoaderType::NeoForge),
            _ => None,
        })
        .collect()
}

pub(crate) fn loader_name(loader: ModLoaderType) -> &'static str {
    match loader {
        ModLoaderType::Any => "any",
        ModLoaderType::Forge => "forge",
        ModLoaderType::Cauldron => "cauldron",
        ModLoaderType::LiteLoader => "liteloader",
        ModLoaderType::Fabric => "fabric",
        ModLoaderType::Quilt => "quilt",
        ModLoaderType::NeoForge => "neoforge",
    }
}

/// Loader names carried as tags in CurseForge file metadata.
pub fn loader_tags(tags: &[String]) -> Vec<String> {
    project_loaders(tags, &[])
}

/// Project indexes can name loaders missing from the tags on the latest files.
pub fn project_loaders(
    tags: &[String],
    indexes: &[axlauncher_spi::curseforge::FileIndex],
) -> Vec<String> {
    [
        ModLoaderType::Forge,
        ModLoaderType::Cauldron,
        ModLoaderType::LiteLoader,
        ModLoaderType::Fabric,
        ModLoaderType::Quilt,
        ModLoaderType::NeoForge,
    ]
    .into_iter()
    .filter(|&loader| {
        indexes
            .iter()
            .any(|file| file.mod_loader == Some(loader as u8))
            || tags
                .iter()
                .any(|tag| tag.eq_ignore_ascii_case(loader_name(loader)))
    })
    .map(loader_name)
    .map(str::to_owned)
    .collect()
}

/// A filtered CurseForge result can establish loader support without a loader tag.
pub(crate) fn matches_target(
    record: &VersionRecord,
    target: &Target,
    curseforge_loader_filtered: bool,
) -> bool {
    let Some(platform) = record.reference.platform() else {
        return false;
    };
    matches_release(
        platform,
        &record.game_versions,
        &record.loaders,
        target,
        curseforge_loader_filtered,
    )
}

/// Tests catalog release metadata against the same instance rules used during installation.
pub fn matches_release(
    platform: Platform,
    game_versions: &[String],
    loaders: &[String],
    target: &Target,
    curseforge_loader_filtered: bool,
) -> bool {
    if !game_versions.iter().any(|game| game == target.minecraft()) {
        return false;
    }
    match platform {
        Platform::Modrinth => loaders
            .iter()
            .any(|loader| target.loaders().contains(loader)),
        Platform::CurseForge => {
            is_pack(target)
                || curseforge_loader_filtered
                || target.loaders().iter().any(|loader| {
                    loaders.contains(loader)
                        || game_versions
                            .iter()
                            .any(|tag| tag.eq_ignore_ascii_case(loader))
                })
        }
    }
}

pub(crate) fn is_pack(target: &Target) -> bool {
    matches!(
        target.loaders().first().map(String::as_str),
        Some(RESOURCE_PACK_LOADER | DATA_PACK_LOADER | IRIS | OPTIFINE)
    )
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/instance_content/src/targets.rs"]
mod tests;
