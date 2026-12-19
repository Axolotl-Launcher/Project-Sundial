// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub const BMCLAPI: &str = "bmclapi2.bangbang93.com";
pub const MCIM: &str = "mod.mcimirror.top";
pub const ALIYUN: &str = "maven.aliyun.com";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceName {
    Mojang,
    MinecraftAssets,
    MinecraftLibraries,
    Modrinth,
    CurseForge,
    Forge,
    NeoForge,
    Fabric,
    MavenCentral,
    Bmclapi,
    Mcim,
    Aliyun,
    Other,
}

pub(super) fn display_name(host: &str) -> SourceName {
    match host {
        "piston-meta.mojang.com"
        | "piston-data.mojang.com"
        | "launcher.mojang.com"
        | "launchermeta.mojang.com" => SourceName::Mojang,
        "resources.download.minecraft.net" => SourceName::MinecraftAssets,
        "libraries.minecraft.net" => SourceName::MinecraftLibraries,
        "cdn.modrinth.com" => SourceName::Modrinth,
        "edge.forgecdn.net" | "media.forgecdn.net" | "mediafilez.forgecdn.net" => {
            SourceName::CurseForge
        }
        "maven.minecraftforge.net" | "files.minecraftforge.net" => SourceName::Forge,
        "maven.neoforged.net" => SourceName::NeoForge,
        "maven.fabricmc.net" | "meta.fabricmc.net" => SourceName::Fabric,
        "repo.maven.apache.org" | "repo1.maven.org" => SourceName::MavenCentral,
        BMCLAPI => SourceName::Bmclapi,
        MCIM => SourceName::Mcim,
        ALIYUN => SourceName::Aliyun,
        _ => SourceName::Other,
    }
}
