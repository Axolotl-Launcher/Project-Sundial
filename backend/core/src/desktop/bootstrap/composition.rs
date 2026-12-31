// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime};

use axlauncher_download_engine::{DownloadEngine, DownloadPolicy};
use axlauncher_download_spi::PackOrigins;
use axlauncher_network::{DnsResolution, MirrorSettings, ReqwestNetwork};
use axlauncher_spi::Java;
use axlauncher_spi::game::{GameLaunch, GameRun, LaunchError, Launcher};
use axlauncher_storage::DataDir;

use super::name_resolution::DnsHandle;

pub trait Clock: Send + Sync {
    fn now(&self) -> SystemTime;

    fn monotonic_now(&self) -> Instant {
        Instant::now()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

type NetworkFactory =
    Arc<dyn Fn(&MirrorSettings, DnsResolution) -> Result<ReqwestNetwork, String> + Send + Sync>;
type RouteNetworkFactory = Arc<
    dyn Fn(NetworkRoute, &MirrorSettings, DnsResolution) -> Result<ReqwestNetwork, String>
        + Send
        + Sync,
>;
type GameProcess = Arc<dyn for<'a> Fn(GameLaunch<'a>) -> ProcessResult<'a> + Send + Sync>;
type ProcessResult<'a> = Pin<Box<dyn Future<Output = Result<GameRun, LaunchError>> + 'a>>;

const ROUTE_CACHE_LIMIT: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NetworkRoute {
    Mirrors,
    Pack(PackOrigins),
    RoomHelper,
}

#[derive(Default)]
struct SessionNetworks {
    clients: Mutex<
        Vec<(
            (NetworkRoute, MirrorSettings, DnsResolution),
            ReqwestNetwork,
        )>,
    >,
    preferences: Mutex<Option<(MirrorSettings, DnsResolution)>>,
    dns: DnsHandle,
}

#[derive(Clone)]
pub enum DownloadEngineHandle {
    Shared(&'static DownloadEngine),
    Owned(Arc<DownloadEngine>),
}

impl DownloadEngineHandle {
    // no-trace: constructs a download-engine handle; operations trace on the engine.
    pub fn shared() -> Self {
        Self::Shared(DownloadEngine::shared())
    }

    // no-trace: constructs an owned download-engine handle; operations trace on the engine.
    pub fn owned(engine: DownloadEngine) -> Self {
        Self::Owned(Arc::new(engine))
    }

    // no-trace: accesses the download engine behind the handle.
    pub fn engine(&self) -> &DownloadEngine {
        match self {
            Self::Shared(engine) => engine,
            Self::Owned(engine) => engine,
        }
    }
}

#[derive(Clone)]
pub struct DesktopDrivers {
    clock: Arc<dyn Clock>,
    java: Option<Arc<dyn Java + Send + Sync>>,
    process: GameProcess,
    java_discovery: Arc<dyn Fn() -> (Vec<PathBuf>, axlauncher_launch::SystemJava) + Send + Sync>,
    downloads: DownloadEngineHandle,
    network: NetworkFactory,
    route_network: Option<RouteNetworkFactory>,
    networks: Arc<SessionNetworks>,
}

impl DesktopDrivers {
    // no-trace: builds host-backed session drivers; operations trace at the call boundary.
    pub fn desktop() -> Self {
        Self {
            clock: Arc::new(SystemClock),
            java: None,
            process: Arc::new(|launch| Box::pin(axlauncher_launch::ProcessLauncher.launch(launch))),
            java_discovery: Arc::new(|| {
                (
                    axlauncher_java_discovery::scan(),
                    axlauncher_launch::SystemJava::from_environment(),
                )
            }),
            downloads: DownloadEngineHandle::owned(DownloadEngine::default()),
            network: Arc::new(|mirrors, dns| {
                ReqwestNetwork::desktop_with_mirrors(mirrors.clone(), dns)
                    .map_err(|error| error.to_string())
            }),
            route_network: None,
            networks: Arc::default(),
        }
    }

    // no-trace: builder setter for the session clock.
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    // no-trace: builder setter for the Java launcher.
    pub fn with_java(mut self, java: Arc<dyn Java + Send + Sync>) -> Self {
        self.java = Some(java);
        self
    }

    // no-trace: builder setter for the process driver.
    pub fn with_process(
        mut self,
        process: impl for<'a> Fn(GameLaunch<'a>) -> ProcessResult<'a> + Send + Sync + 'static,
    ) -> Self {
        self.process = Arc::new(process);
        self
    }

    // no-trace: builder setter for Java discovery.
    pub fn with_java_discovery(
        mut self,
        discover: impl Fn() -> (Vec<PathBuf>, axlauncher_launch::SystemJava) + Send + Sync + 'static,
    ) -> Self {
        self.java_discovery = Arc::new(discover);
        self
    }

    pub(super) fn discover_java(&self) -> (Vec<PathBuf>, axlauncher_launch::SystemJava) {
        (self.java_discovery)()
    }

    // no-trace: builder setter for the download engine handle.
    pub fn with_downloads(mut self, downloads: DownloadEngineHandle) -> Self {
        self.downloads = downloads;
        self
    }

    // no-trace: builder setter for download preferences.
    pub fn with_download_policy(self, policy: DownloadPolicy) -> Self {
        self.with_downloads(DownloadEngineHandle::owned(DownloadEngine::new(policy)))
    }

    // no-trace: builder setter for the network factory.
    pub fn with_network(
        mut self,
        network: impl Fn(&MirrorSettings, DnsResolution) -> Result<ReqwestNetwork, String>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let network: NetworkFactory = Arc::new(network);
        let routes = Arc::clone(&network);
        self.network = network;
        self.route_network = Some(Arc::new(move |_, mirrors, dns| routes(mirrors, dns)));
        self.networks = Arc::default();
        self
    }

    // no-trace: reads the session clock.
    pub fn now(&self) -> SystemTime {
        self.clock.now()
    }

    pub(super) fn monotonic_now(&self) -> Instant {
        self.clock.monotonic_now()
    }

    pub(super) fn java<'a>(&'a self, registered: &'a impl Java) -> &'a dyn Java {
        match &self.java {
            Some(driver) => driver.as_ref(),
            None => registered,
        }
    }

    // no-trace: accesses the session download engine.
    pub fn downloads(&self) -> &DownloadEngine {
        self.downloads.engine()
    }

    // no-trace: accesses the session network factory.
    pub fn network(
        &self,
        mirrors: &MirrorSettings,
        dns: DnsResolution,
    ) -> Result<ReqwestNetwork, String> {
        self.cached_network(NetworkRoute::Mirrors, mirrors, dns, || {
            (self.network)(mirrors, dns)
        })
    }

    pub(super) fn cached_network(
        &self,
        route: NetworkRoute,
        mirrors: &MirrorSettings,
        dns: DnsResolution,
        build: impl FnOnce() -> Result<ReqwestNetwork, String>,
    ) -> Result<ReqwestNetwork, String> {
        let mut clients = self
            .networks
            .clients
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((_, network)) = clients.iter().find(|((kind, settings, resolution), _)| {
            *kind == route && settings == mirrors && *resolution == dns
        }) {
            return Ok(network.clone());
        }
        let network = match (&self.route_network, route) {
            (Some(factory), route) if !matches!(route, NetworkRoute::Mirrors) => {
                factory(route, mirrors, dns)?
            }
            _ => build()?,
        };
        if clients.len() == ROUTE_CACHE_LIMIT {
            clients.remove(0);
        }
        clients.push(((route, mirrors.clone(), dns), network.clone()));
        Ok(network)
    }

    pub(super) fn configure_network(&self, mirrors: MirrorSettings, dns: DnsResolution) {
        self.networks.dns.configure(dns);
        *self
            .networks
            .preferences
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some((mirrors, dns));
    }

    pub(super) fn content_mirrors(&self) -> Option<MirrorSettings> {
        self.networks
            .preferences
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|(mirrors, _)| mirrors.clone())
    }

    pub(super) fn dns(&self) -> DnsResolution {
        self.networks.dns.resolution()
    }

    pub(super) fn dns_handle(&self) -> DnsHandle {
        self.networks.dns.clone()
    }

    // no-trace: reads the session DNS preference.
    pub fn dns_resolution(&self) -> DnsResolution {
        self.dns()
    }
}

impl Launcher for DesktopDrivers {
    async fn launch(&self, launch: GameLaunch<'_>) -> Result<GameRun, LaunchError> {
        (self.process)(launch).await
    }
}

pub struct DesktopComposition {
    paths: io::Result<DataDir>,
    drivers: DesktopDrivers,
}

impl DesktopComposition {
    // no-trace: constructs the desktop composition around a data root.
    pub fn desktop(paths: io::Result<DataDir>) -> Self {
        Self::with_drivers(paths, DesktopDrivers::desktop())
    }

    // no-trace: builder setter for session drivers.
    pub fn with_drivers(paths: io::Result<DataDir>, drivers: DesktopDrivers) -> Self {
        Self { paths, drivers }
    }

    // no-trace: accesses the session drivers.
    pub fn drivers(mut self, drivers: DesktopDrivers) -> Self {
        self.drivers = drivers;
        self
    }

    pub(super) fn into_parts(self) -> (io::Result<DataDir>, DesktopDrivers) {
        (self.paths, self.drivers)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/composition.rs"]
mod tests;
