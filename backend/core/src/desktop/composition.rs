// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The desktop composition root: the single place where Core receives its
//! runtime drivers.
//!
//! A desktop session is assembled here from replaceable driver ports: the wall
//! clock, the Java launcher, the download engine, the network factory and the
//! data directory. Tests and headless entry points can substitute their own
//! drivers instead of reaching for process-global state. No third-party
//! dependency-injection framework is involved; the root is a plain struct.

use std::io;
use std::sync::Arc;
use std::time::SystemTime;

use axlauncher_download_engine::{DownloadEngine, DownloadPolicy};
use axlauncher_network::{DnsResolution, MirrorSettings, ReqwestNetwork};
use axlauncher_spi::Java;
use axlauncher_storage::DataDir;

use super::bootstrap::{self, StartupSnapshot};
use super::events::{DesktopEventStartupError, DesktopLifecycle};

/// Wall-clock driver.
pub trait Clock: Send + Sync {
    /// The current wall-clock time.
    fn now(&self) -> SystemTime;
}

/// The host system clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

type NetworkFactory =
    Arc<dyn Fn(&MirrorSettings, DnsResolution) -> Result<ReqwestNetwork, String> + Send + Sync>;

/// A download engine either shared with the process or owned by this session.
#[derive(Clone)]
pub enum DownloadEngineHandle {
    /// The process-wide desktop engine.
    Shared(&'static DownloadEngine),
    /// An engine owned by the composition.
    Owned(Arc<DownloadEngine>),
}

impl DownloadEngineHandle {
    /// The engine every desktop transfer uses unless one is injected.
    pub fn shared() -> Self {
        Self::Shared(DownloadEngine::shared())
    }

    /// An isolated engine for a session with its own policy.
    pub fn owned(engine: DownloadEngine) -> Self {
        Self::Owned(Arc::new(engine))
    }

    /// The engine behind this handle.
    pub fn engine(&self) -> &DownloadEngine {
        match self {
            Self::Shared(engine) => engine,
            Self::Owned(engine) => engine,
        }
    }
}

/// The runtime drivers a desktop session is assembled with.
#[derive(Clone)]
pub struct DesktopDrivers {
    clock: Arc<dyn Clock>,
    java: Arc<dyn Java + Send + Sync>,
    downloads: DownloadEngineHandle,
    network: NetworkFactory,
}

impl DesktopDrivers {
    /// Drivers backed by the host system: system clock, system Java, the
    /// shared download engine and the desktop network client.
    pub fn desktop() -> Self {
        Self {
            clock: Arc::new(SystemClock),
            java: Arc::new(axlauncher_launch::SystemJava::from_environment()),
            downloads: DownloadEngineHandle::shared(),
            network: Arc::new(|mirrors, dns| {
                ReqwestNetwork::desktop_with_mirrors(mirrors.clone(), dns)
                    .map_err(|error| error.to_string())
            }),
        }
    }

    /// Uses the given clock.
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Uses the given Java launcher.
    pub fn with_java(mut self, java: Arc<dyn Java + Send + Sync>) -> Self {
        self.java = java;
        self
    }

    /// Uses the given download engine handle.
    pub fn with_downloads(mut self, downloads: DownloadEngineHandle) -> Self {
        self.downloads = downloads;
        self
    }

    /// Uses an isolated download engine with the given policy.
    pub fn with_download_policy(self, policy: DownloadPolicy) -> Self {
        self.with_downloads(DownloadEngineHandle::owned(DownloadEngine::new(policy)))
    }

    /// Builds session networks with the given factory.
    pub fn with_network(
        mut self,
        network: impl Fn(&MirrorSettings, DnsResolution) -> Result<ReqwestNetwork, String>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.network = Arc::new(network);
        self
    }

    /// The session clock.
    pub fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    /// The Java launcher.
    pub fn java(&self) -> &dyn Java {
        self.java.as_ref()
    }

    /// The download engine.
    pub fn downloads(&self) -> &DownloadEngine {
        self.downloads.engine()
    }

    /// Builds a network client for the given mirror and DNS settings.
    pub fn network(
        &self,
        mirrors: &MirrorSettings,
        dns: DnsResolution,
    ) -> Result<ReqwestNetwork, String> {
        (self.network)(mirrors, dns)
    }
}

/// The assembled desktop session: resolved storage plus its drivers.
pub struct DesktopComposition {
    paths: io::Result<DataDir>,
    drivers: DesktopDrivers,
}

impl DesktopComposition {
    /// A desktop session for the given data directory and default drivers.
    pub fn desktop(paths: io::Result<DataDir>) -> Self {
        Self::with_drivers(paths, DesktopDrivers::desktop())
    }

    /// A desktop session with the given drivers.
    pub fn with_drivers(paths: io::Result<DataDir>, drivers: DesktopDrivers) -> Self {
        Self { paths, drivers }
    }

    /// Replaces the session's drivers.
    pub fn drivers(mut self, drivers: DesktopDrivers) -> Self {
        self.drivers = drivers;
        self
    }

    /// Starts the desktop event lifecycle and bootstraps Core with the
    /// session's drivers. The returned snapshot carries the same drivers.
    pub fn start(self) -> Result<(StartupSnapshot, DesktopLifecycle), DesktopEventStartupError> {
        let mut lifecycle = DesktopLifecycle::start()?;
        let snapshot = bootstrap::initialize_with(&mut lifecycle, self.paths, &self.drivers);
        Ok((snapshot, lifecycle))
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/desktop/composition.rs"]
mod tests;
