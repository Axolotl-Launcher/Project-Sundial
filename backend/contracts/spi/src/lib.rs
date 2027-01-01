// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod cancellation;
pub use cancellation::Cancellation;
pub mod credentials;
pub mod curseforge;
pub mod game;
pub mod mc_version;
pub mod modrinth;

use std::path::{Path, PathBuf};

mod loader;
pub use loader::{
    AdjunctLoader, LaunchProfile, LoaderCapabilities, LoaderError, LoaderFile, LoaderInstaller,
    LoaderKind, LoaderProfile, LoaderRequest, LoaderResolution, LoaderVersion, ModLoader,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JavaMode {
    Windowed,
    Console,
}

pub trait Java {
    fn executable(&self, mode: JavaMode) -> Option<PathBuf>;

    fn executable_for(&self, major: u32, mode: JavaMode) -> Option<PathBuf>;

    fn executable_at(&self, path: &Path, major: Option<u32>, mode: JavaMode) -> Option<PathBuf>;
}

pub trait Telemetry {
    fn record(&self, event: Event);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub name: String,
}
