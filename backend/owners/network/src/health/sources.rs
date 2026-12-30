// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Book, Duration, Entry, Gate, Instant, Origin, PoisonError};

/// Age after which a health sample is stale.
const STALE_SAMPLE_AGE: std::time::Duration = Duration::from_secs(60);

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

/// Measurements for desktop display. No candidate lookup or circuit admission occurs here.
pub struct HostSample {
    pub name: SourceName,
    pub gate: Gate,
    pub degraded: bool,
    pub latency: Option<Duration>,
    pub bytes_per_second: Option<u64>,
}

pub fn recent_sources() -> Vec<HostSample> {
    super::shared().recent(Instant::now())
}

impl Entry {
    pub(super) fn sample(&self, origin: &Origin, now: Instant) -> Option<(Instant, HostSample)> {
        let Origin::Tuple(_, host, _) = origin else {
            return None;
        };
        let updated = self.seen?;
        let gate = self.gate(now);
        if self.active == 0
            && now.saturating_duration_since(updated) > STALE_SAMPLE_AGE
            && !matches!(gate, Gate::Open(_))
        {
            return None;
        }
        Some((
            updated,
            HostSample {
                name: display_name(&host.to_string()),
                gate,
                degraded: self.degraded(now),
                latency: self.latency,
                bytes_per_second: self.rate.map(|rate| rate.round() as u64),
            },
        ))
    }
}

impl Book {
    pub(super) fn recent(&self, now: Instant) -> Vec<HostSample> {
        let entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut samples = entries
            .iter()
            .filter_map(|(origin, entry)| entry.sample(origin, now))
            .collect::<Vec<_>>();
        drop(entries);
        samples.sort_by_key(|(updated, _)| std::cmp::Reverse(*updated));
        samples.into_iter().map(|(_, sample)| sample).collect()
    }
}
