// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop application services and their wiring ports.

use std::future::Future;
use std::num::NonZeroU16;
use std::sync::Arc;
use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};

#[path = "desktop/accounts/service.rs"]
pub mod accounts;
#[path = "ai_server.rs"]
pub mod ai_server;
#[path = "bootstrap.rs"]
pub mod bootstrap;
#[path = "desktop/bootstrap/composition.rs"]
pub mod composition;
pub mod content_catalog;
#[path = "desktop_data.rs"]
pub mod data;
#[path = "desktop_discovery.rs"]
pub mod discovery;
#[path = "desktop/instance_settings/directory.rs"]
pub mod instance_queries;
#[path = "desktop/accounts/skin.rs"]
pub mod player_skin;
pub use content_catalog::desktop_service as curseforge;
pub use content_catalog::modrinth_service as modrinth;
pub use launching::{diagnostics, log_share};
#[path = "downloads/center.rs"]
mod download_center;
#[path = "downloads/options.rs"]
mod download_options;
#[path = "downloads/progress.rs"]
mod download_progress;
#[path = "downloads/sources.rs"]
mod download_sources;
#[path = "downloads/task.rs"]
mod download_task;
#[path = "downloads/downloader.rs"]
mod download_transfer;
#[path = "downloads/transport.rs"]
mod download_transport;
#[path = "downloads/contract.rs"]
pub mod downloads;
pub mod events;
#[path = "desktop/installation/service.rs"]
pub mod installation;
#[path = "desktop/instance_model/discovery.rs"]
pub mod instance_discovery;
#[path = "desktop/instance_model/identity.rs"]
mod instance_identity;
#[path = "desktop/instance_model/model.rs"]
pub mod instance_model;
#[path = "desktop/instance_model/pack.rs"]
mod instance_pack;
#[path = "desktop/instance_settings/tree_commands.rs"]
mod instance_pipeline;
#[path = "desktop/instance_settings/selection.rs"]
mod instance_selection;
pub mod instance_settings;
mod instance_snapshot;
pub mod instances;
pub mod java;
#[path = "desktop_lab_minecraft.rs"]
pub mod lab_minecraft;
pub mod launching;
#[path = "desktop/launching/loader_support.rs"]
pub mod loader_support;
#[path = "desktop/modpacks/service.rs"]
pub mod modpacks;
#[path = "desktop/launching/rooms.rs"]
pub mod rooms;
#[path = "desktop/workspace_relocation.rs"]
pub mod workspace_relocation;
pub use content_catalog::images as project_images;
#[path = "banner_designer.rs"]
pub mod banner_designer;
#[path = "desktop/bootstrap/name_resolution.rs"]
pub(crate) mod name_resolution;
#[path = "schematic/service.rs"]
pub mod schematic;
#[path = "seed_history.rs"]
pub mod seed_history;
pub mod seed_map;
pub mod settings;
#[path = "desktop/bootstrap/system_access.rs"]
pub mod system_access;

pub use events::content;

const EVENT_SCHEMA_VERSION: NonZeroU16 = NonZeroU16::MIN.saturating_add(1);

/// The shared desktop runtime, for driving Core work from threads outside it.
#[derive(Clone)]
pub struct DesktopRuntime {
    handle: tokio::runtime::Handle,
    stop: CancellationToken,
    local_reads: Arc<tokio::sync::RwLock<()>>,
    _dns_binding: Option<Arc<name_resolution::DnsBinding>>,
}

#[derive(Debug, thiserror::Error)]
pub enum BackgroundError {
    #[error("Launcher is closing.")]
    Closed,
    #[error("Desktop background task failed: {0}")]
    Failed(#[source] tokio::task::JoinError),
}

impl DesktopRuntime {
    #[cfg(test)]
    fn new(handle: &tokio::runtime::Handle) -> Self {
        Self {
            handle: handle.clone(),
            stop: CancellationToken::new(),
            local_reads: Arc::default(),
            _dns_binding: None,
        }
    }

    fn with_dns(handle: &tokio::runtime::Handle, dns: name_resolution::DnsHandle) -> Self {
        Self {
            handle: handle.clone(),
            stop: CancellationToken::new(),
            local_reads: Arc::default(),
            _dns_binding: Some(Arc::new(dns.bind(handle))),
        }
    }

    fn close_background(&self) {
        self.stop.cancel();
    }

    fn spawn<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
    ) -> tokio::task::JoinHandle<T> {
        self.handle.spawn(work)
    }

    fn spawn_blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> tokio::task::JoinHandle<T> {
        self.handle.spawn_blocking(work)
    }

    fn timeout<F: Future>(
        &self,
        deadline: std::time::Duration,
        work: F,
    ) -> tokio::time::Timeout<F> {
        let _runtime = self.handle.enter();
        tokio::time::timeout(deadline, work)
    }

    async fn drain_local_reads(&self) {
        drop(self.local_reads.write().await);
    }

    /// Drives a disposable future that must stay on the caller's thread.
    fn wait_local_background<T>(
        &self,
        operation: impl Future<Output = T>,
    ) -> Result<T, BackgroundError> {
        let _reader = self
            .local_reads
            .try_read()
            .map_err(|_| BackgroundError::Closed)?;
        if self.stop.is_cancelled() {
            return Err(BackgroundError::Closed);
        }
        self.drive_owner_work(async {
            tokio::select! {
                biased;
                () = self.stop.cancelled() => Err(BackgroundError::Closed),
                result = operation => Ok(result),
            }
        })
    }

    /// Runs disposable work on the shared executor. Closing the session or
    /// dropping the caller cancels the task.
    // no-trace: spawns disposable session work; the caller owns the operation span.
    pub(crate) async fn background<T: Send + 'static>(
        &self,
        operation: impl Future<Output = T> + Send + 'static,
    ) -> Result<T, BackgroundError> {
        if self.stop.is_cancelled() {
            return Err(BackgroundError::Closed);
        }
        let stop = self.stop.clone();
        let task = AbortOnDropHandle::new(self.handle.spawn(async move {
            tokio::select! {
                biased;
                () = stop.cancelled() => Err(BackgroundError::Closed),
                result = operation => Ok(result),
            }
        }));
        match task.await {
            Ok(result) => result,
            Err(error) if error.is_cancelled() && self.stop.is_cancelled() => {
                Err(BackgroundError::Closed)
            }
            Err(error) => {
                tracing::error!(%error, "desktop background task failed");
                Err(BackgroundError::Failed(error))
            }
        }
    }

    fn wait_background<T: Send + 'static>(
        &self,
        operation: impl Future<Output = T> + Send + 'static,
    ) -> Result<T, BackgroundError> {
        self.drive_owner_work(self.background(operation))
    }

    /// Drives `operation` to completion from a thread outside any async task.
    ///
    /// The future runs on the calling thread, while tasks it spawns, such as
    /// pooled HTTP connections, live on the shared runtime and outlive the call.
    // no-trace: drives a future on the session runtime; the operation owns its span.
    pub(crate) fn drive_owner_work<T>(&self, operation: impl Future<Output = T>) -> T {
        self.handle.block_on(operation)
    }
}

/// Drives `operation` from a blocking-pool thread of the shared runtime.
fn on_current_runtime<T>(operation: impl Future<Output = T>) -> std::io::Result<T> {
    let runtime = tokio::runtime::Handle::try_current().map_err(std::io::Error::other)?;
    Ok(runtime.block_on(operation))
}

/// Drives one future in a test that has no desktop runtime of its own.
#[cfg(test)]
fn on_test_runtime<T>(operation: impl Future<Output = T>) -> std::io::Result<T> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    Ok(runtime.block_on(operation))
}
