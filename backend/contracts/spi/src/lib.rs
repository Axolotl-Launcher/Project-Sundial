// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Service provider interfaces.
//!
//! A port is a trait a system implements and the rest of the program calls.
//! Consumers use the port; application wiring selects the concrete provider.
//! Desktop workflows wire their providers in `axlauncher_core::desktop`, so
//! swapping an implementation does not change the resource-owning systems.
//!
//! Traits here use return-position `impl Trait` rather than the `async_trait`
//! macro: the workspace's MSRV supports it, and it avoids a box per call.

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
    LaunchProfile, LoaderCapabilities, LoaderError, LoaderFile, LoaderInstaller, LoaderKind,
    LoaderProfile, LoaderRequest, LoaderResolution, LoaderVersion, ModLoader, VersionDocument,
};

/// Which of the platform's Java executables to run.
///
/// Windows ships two: `javaw.exe` opens no console window, which is what the
/// game wants, while `java.exe` keeps stdout available for a probe or helper
/// whose output is read. Elsewhere they are the same binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JavaMode {
    /// No console window; for the game itself.
    Windowed,
    /// Console attached; for probes and helpers whose output is read.
    Console,
}

/// Locates the Java runtime the game will run on.
///
/// Discovery differs per platform — the variable names and search locations are
/// not shared — so callers ask this port instead of inspecting the environment
/// themselves.
pub trait Java {
    /// Resolves the platform default when the caller has no version requirement.
    fn executable(&self, mode: JavaMode) -> Option<PathBuf>;

    /// Resolves an executable whose runtime reports `major`.
    ///
    /// A version document states the major version its classes need. Returning
    /// a runtime of a different major starts the game on a JVM that cannot load
    /// it, and the failure surfaces as a class-file error instead of a message
    /// about Java. A provider answers `None` when it cannot find a matching
    /// runtime, so the caller can say which version is missing rather than
    /// starting the game on the wrong one.
    fn executable_for(&self, major: u32, mode: JavaMode) -> Option<PathBuf>;

    /// Validates the requested installation for this mode and optional major.
    fn executable_at(&self, path: &Path, major: Option<u32>, mode: JavaMode) -> Option<PathBuf>;
}

/// Records what the launcher did.
pub trait Telemetry {
    fn record(&self, event: Event);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub name: String,
}
