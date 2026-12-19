// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A read-only projection of observed origins into a fixed set of display names.

use std::collections::BTreeMap;
use std::time::Duration;

use axlauncher_network::health::{HostSample, recent_sources};
use axlauncher_network_spi::Gate;

use crate::desktop::download_options::{ALIYUN, BMCLAPI, MCIM};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceState {
    Ready,
    Degraded,
    Open,
    Probe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceStatus {
    pub name: SourceName,
    pub state: SourceState,
    pub latency: Option<Duration>,
    pub bytes_per_second: Option<u64>,
}

/// The newest observation per service, in stable display order.
pub fn source_status() -> Vec<SourceStatus> {
    project(recent_sources())
}

fn project(samples: Vec<HostSample>) -> Vec<SourceStatus> {
    let mut rows = BTreeMap::new();
    for sample in samples {
        let name = display_name(&sample.host);
        let state = match sample.gate {
            Gate::Ready if sample.degraded => SourceState::Degraded,
            Gate::Ready => SourceState::Ready,
            Gate::Probe => SourceState::Probe,
            Gate::Open(_) => SourceState::Open,
        };
        rows.entry(name).or_insert(SourceStatus {
            name,
            state,
            latency: sample.latency,
            bytes_per_second: sample.bytes_per_second,
        });
    }
    rows.into_values().collect()
}

fn display_name(host: &str) -> SourceName {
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

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/downloads/sources.rs"]
mod tests;
