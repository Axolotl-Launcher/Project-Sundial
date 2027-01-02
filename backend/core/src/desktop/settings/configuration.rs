// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use axlauncher_domain::memory::MemoryAllocation;
use axlauncher_state::locations::{Locations, PendingWorkspace, load_locations};
use axlauncher_state::{
    self as state, DownloadSource, LauncherLanguage, MinecraftRoot, MotionPreference, SettingsData,
    SettingsError, SettingsOrigin, SourcePreference, ThemeChoice,
};
use axlauncher_storage::DataDir;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SettingsOriginView {
    Created,
    #[default]
    Stored,
    Quarantined {
        path: PathBuf,
    },
}

impl From<SettingsOrigin> for SettingsOriginView {
    fn from(origin: SettingsOrigin) -> Self {
        match origin {
            SettingsOrigin::Created => Self::Created,
            SettingsOrigin::Stored => Self::Stored,
            SettingsOrigin::Quarantined { path } => Self::Quarantined { path },
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ServiceSourceOptions {
    metadata: SourcePreference,
    files: SourcePreference,
    maven_central: SourcePreference,
    content_files: SourcePreference,
    fallen_proxy: bool,
}

impl ServiceSourceOptions {
    pub const fn preference(&self, source: DownloadSource) -> SourcePreference {
        match source {
            DownloadSource::MinecraftMetadata => self.metadata,
            DownloadSource::MinecraftFiles => self.files,
            DownloadSource::MavenCentral => self.maven_central,
            DownloadSource::ContentFiles => self.content_files,
        }
    }

    pub const fn fallen_proxy(&self) -> bool {
        self.fallen_proxy
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingsSnapshot {
    data: SettingsData,
    locations: Locations,
    origin: SettingsOriginView,
    physical_memory_mib: u32,
}

impl SettingsSnapshot {
    pub fn download_options(settings: Option<&Self>) -> super::DownloadOptions {
        let sources = settings.map(Self::service_sources).unwrap_or_default();
        super::DownloadOptions::from_preferences(
            sources.preference(DownloadSource::MinecraftMetadata),
            sources.preference(DownloadSource::MinecraftFiles),
            sources.preference(DownloadSource::MavenCentral),
            sources.preference(DownloadSource::ContentFiles),
        )
    }

    pub fn home(&self) -> super::HomePreferences {
        self.data.home()
    }

    pub fn pinned_servers(&self, key: &str) -> &[super::Server] {
        self.data.pinned_servers(key)
    }

    pub fn is_favorite(&self, entry: &super::super::instance_model::Instance) -> bool {
        self.data.is_favorite(&entry.preference_key())
    }

    pub fn theme(&self) -> ThemeChoice {
        self.data.theme()
    }

    // no-trace: Reads the accent from the current settings snapshot.
    pub fn accent(&self) -> super::AccentPreferences {
        self.data.accent()
    }

    // no-trace: Checks the current accent without submitting a settings command.
    pub fn accent_needs_reset(&self) -> bool {
        self.data.accent_needs_reset()
    }

    // no-trace: Simulates the selected fields on a snapshot without submitting a command.
    pub(super) fn would_change(&self, changes: Vec<state::SettingsChange>) -> bool {
        let mut edited = self.data.clone();
        for change in changes {
            edited.apply_change(change);
        }
        edited != self.data
    }

    // no-trace: Reads the already-loaded navigation snapshot without dispatch or I/O.
    pub fn navigation(&self) -> super::NavigationPreferences {
        self.data.navigation()
    }

    // no-trace: reads the cached settings snapshot field for startup and UI consumers.
    pub fn motion_preference(&self) -> MotionPreference {
        self.data.motion_preference()
    }

    pub fn launcher_language(&self) -> LauncherLanguage {
        self.data.launcher_language()
    }

    pub fn workspace(&self) -> Option<&Path> {
        self.locations.workspace()
    }

    pub fn pending_workspace(&self) -> Option<&PendingWorkspace> {
        self.locations.pending_workspace()
    }

    pub fn instance_roots(
        settings: Option<&Self>,
    ) -> impl Iterator<Item = crate::desktop::instance_model::InstanceRoot> + '_ {
        use crate::desktop::instance_model::InstanceRoot;
        let registered = settings.into_iter().flat_map(Self::minecraft_roots);
        std::iter::once(InstanceRoot::Workspace)
            .chain(registered.cloned().map(InstanceRoot::Minecraft))
    }

    pub fn minecraft_roots(&self) -> impl ExactSizeIterator<Item = &MinecraftRoot> {
        self.locations.minecraft_roots()
    }

    pub fn memory(&self) -> MemoryAllocation {
        self.data.memory()
    }

    pub fn physical_memory_mib(&self) -> u32 {
        self.physical_memory_mib
    }

    pub fn download_connections(&self) -> std::num::NonZeroU32 {
        self.data.download_limits().0
    }

    pub fn download_speed_limit(&self) -> Option<std::num::NonZeroU64> {
        self.data.download_limits().1
    }

    pub const fn use_doh(&self) -> bool {
        self.data.use_doh()
    }

    pub(in crate::desktop) fn apply_network_settings(
        settings: Option<&Self>,
        drivers: &crate::desktop::composition::DesktopDrivers,
    ) {
        let defaults = Self::default();
        let settings = settings.unwrap_or(&defaults);
        crate::desktop::download_transport::configure_limits(
            drivers,
            settings.download_connections(),
            settings.download_speed_limit(),
        );
        let dns = if settings.use_doh() {
            axlauncher_network::DnsResolution::Doh
        } else {
            axlauncher_network::DnsResolution::System
        };
        drivers.configure_network(Self::download_options(Some(settings)).mirrors(), dns);
    }

    pub fn service_sources(&self) -> ServiceSourceOptions {
        ServiceSourceOptions {
            metadata: self.data.download_source(DownloadSource::MinecraftMetadata),
            files: self.data.download_source(DownloadSource::MinecraftFiles),
            maven_central: self.data.download_source(DownloadSource::MavenCentral),
            content_files: self.data.download_source(DownloadSource::ContentFiles),
            fallen_proxy: self.data.use_fallen_proxy(),
        }
    }

    pub fn origin(&self) -> &SettingsOriginView {
        &self.origin
    }

    pub(crate) fn from_state(
        data: SettingsData,
        origin: SettingsOrigin,
        locations: Locations,
    ) -> Self {
        const BYTES_PER_MIB: u64 = 1024 * 1024;
        let physical_memory = axlauncher_storage::PhysicalMemory::read();
        Self {
            data,
            locations,
            origin: origin.into(),
            physical_memory_mib: u32::try_from(physical_memory.total_bytes() / BYTES_PER_MIB)
                .unwrap_or(u32::MAX),
        }
    }

    #[cfg(test)]
    pub(crate) fn data_mut(&mut self) -> &mut SettingsData {
        &mut self.data
    }
}

pub fn load(data: &DataDir) -> Result<SettingsSnapshot, SettingsError> {
    let loaded = state::load_settings(data)?;
    let locations = load_locations(data).map_err(SettingsError::Locations)?;
    Ok(SettingsSnapshot::from_state(
        loaded.data,
        loaded.origin,
        locations,
    ))
}
