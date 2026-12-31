// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::ProjectKind;

pub(super) fn modrinth_section(kind: ProjectKind) -> Option<&'static str> {
    Some(match kind {
        ProjectKind::Mod => "mod",
        ProjectKind::Modpack => "modpack",
        ProjectKind::ResourcePack => "resourcepack",
        ProjectKind::Shader => "shader",
        ProjectKind::DataPack => "datapack",
        ProjectKind::Plugin => "plugin",
        ProjectKind::World | ProjectKind::Customization | ProjectKind::AddOn => return None,
    })
}

pub(super) fn curseforge_class(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::Mod => "mc-mods",
        ProjectKind::Modpack => "modpacks",
        ProjectKind::ResourcePack => "texture-packs",
        ProjectKind::Shader => "shaders",
        ProjectKind::DataPack => "data-packs",
        ProjectKind::Plugin => "bukkit-plugins",
        ProjectKind::World => "worlds",
        ProjectKind::Customization => "customization",
        ProjectKind::AddOn => "mc-addons",
    }
}
