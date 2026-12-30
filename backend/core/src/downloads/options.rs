// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop transfer routes and metadata network configuration.

use axlauncher_network::{MirrorHosts, MirrorPreference, MirrorSettings, ReqwestNetwork};
use axlauncher_network_spi::ServiceHost;
use axlauncher_state::SourcePreference;

use axlauncher_network::health::{ALIYUN, BMCLAPI, MCIM};

use super::composition::DesktopDrivers;

/// Provider routes used by desktop downloads and metadata.
#[derive(Clone, PartialEq, Eq)]
pub struct DownloadOptions {
    mirrors: MirrorSettings,
}

impl DownloadOptions {
    pub(in crate::desktop) fn from_preferences(
        metadata: SourcePreference,
        files: SourcePreference,
        maven_central: SourcePreference,
        content_files: SourcePreference,
    ) -> Self {
        let mirrors = MirrorSettings {
            metadata: mirror_preference(metadata),
            files: mirror_preference(files),
            maven_central: mirror_preference(maven_central),
            content_files: mirror_preference(content_files),
            hosts: MirrorHosts {
                bmclapi: Some(service_host(BMCLAPI)),
                mcim: Some(service_host(MCIM)),
                aliyun: Some(service_host(ALIYUN)),
            },
        };
        Self { mirrors }
    }

    pub(in crate::desktop) fn mirrors(&self) -> MirrorSettings {
        self.mirrors.clone()
    }

    pub(in crate::desktop) fn network(
        &self,
        drivers: &DesktopDrivers,
    ) -> Result<ReqwestNetwork, String> {
        drivers.network(&self.mirrors, drivers.dns())
    }
}

fn mirror_preference(preference: SourcePreference) -> MirrorPreference {
    match preference {
        SourcePreference::Auto => MirrorPreference::Auto,
        SourcePreference::OfficialOnly => MirrorPreference::OfficialOnly,
        SourcePreference::MirrorPreferred => MirrorPreference::MirrorPreferred,
    }
}

fn service_host(host: &str) -> ServiceHost {
    host.parse().unwrap_or_else(|_| {
        axlauncher_observability::fatal("Invalid built-in download host");
        std::process::abort()
    })
}
