// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::File;
use std::future::pending;
use std::io;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, atomic::AtomicU64};

use crate::stage::{Stage, Staged};
use crate::{
    ranges::{FileTransfer, TransferMode},
    retry::WaitBudget,
    verify::verify,
};
use axlauncher_download_spi::{DownloadFailure, ExtraDigest, TransferStats};
use axlauncher_network_spi::Network;
use axlauncher_storage::AtomicFile;

use crate::DownloadJob;
use crate::blocking::{blocking, until_cancelled};
use crate::resources::Quotas;

use crate::transfer::{TransferError, TransferResources};
use crate::verify::{Verification, already_verified, trusted};
use crate::weighted::WeightedConnections;

mod admission;
mod candidates;
mod rescue;
mod source;
mod workers;
pub use crate::profile::DownloadPolicy;
use admission::SourceResources;
use candidates::Candidates;
use source::{Source, SourcePriority};
pub use workers::DownloadWorkers;

/// The scheduler and shared resources for full and ranged file transfers.
pub struct DownloadEngine {
    storage: std::sync::RwLock<Option<axlauncher_storage::DataDir>>,
    policy: DownloadPolicy,
    resources: TransferResources,
    hosts: Quotas<String>,
    lanes: [rescue::LaneFiles; 3],
    destinations: Quotas<PathBuf>,
    connection_shares: [WeightedConnections; 3],
}

impl Default for DownloadEngine {
    fn default() -> Self {
        Self::new(DownloadPolicy::default())
    }
}

impl DownloadEngine {
    /// A policy instance whose jobs share connection, buffer and bandwidth quotas.
    pub fn new(policy: DownloadPolicy) -> Self {
        Self {
            storage: std::sync::RwLock::default(),
            resources: TransferResources::new(
                policy.connections,
                policy.buffer_bytes,
                policy.bytes_per_second,
            ),
            hosts: Quotas::default(),
            lanes: Default::default(),
            destinations: Quotas::default(),
            connection_shares: std::array::from_fn(|_| {
                WeightedConnections::new(policy.connections.get(), policy.min_split.get())
            }),
            policy,
        }
    }

    /// The shared scheduler every desktop and converter transfer runs through.
    pub fn shared() -> &'static Self {
        static SHARED_ENGINE: LazyLock<DownloadEngine> = LazyLock::new(DownloadEngine::default);
        &SHARED_ENGINE
    }

    /// Installs the launcher storage scope used by resumable file transfers.
    pub fn initialize_storage(&self, data: axlauncher_storage::DataDir) {
        *self
            .storage
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(data);
    }

    /// Changes global connection admission immediately for queued jobs.
    pub fn set_connection_limit(&self, limit: NonZeroUsize) {
        self.resources.set_connection_limit(limit);
        for lane in &self.connection_shares {
            lane.set_limit(limit.get());
        }
    }

    /// `None` removes the shared bandwidth cap immediately.
    pub fn set_speed_limit(&self, limit: Option<NonZeroU64>) {
        self.resources.set_speed_limit(limit);
    }

    /// Takes a snapshot of active connections and received bytes.
    pub fn stats(&self) -> TransferStats {
        let (active_connections, connection_limit, window) = self.resources.connection_usage();
        let (hedges_active, hedges_won) = self.resources.hedges.counts();
        TransferStats {
            window,
            hedges_active,
            hedges_won,
            active_connections,
            connection_limit,
            connections_per_file: self.policy.connections_per_file.get(),
            protocol: self.policy.protocol,
            bytes_received: self.resources.bytes_received(),
            resumed_bytes: self.resources.resumed_bytes(),
        }
    }

    /// Reuses a verified file or tries its sources and promotes a verified transfer.
    ///
    /// Retry delays require a Tokio time driver.
    pub async fn download(
        &self,
        network: &impl Network,
        job: DownloadJob<'_>,
    ) -> Result<(), String> {
        self.download_job(network, job, None, pending(), || true, &Arc::default())
            .await
            .map_err(|error| error.to_string())
    }

    /// Applies additional integrity checks to cached files and each source before promotion.
    ///
    /// The verifier starts at byte zero and signals a mismatch with `InvalidData`.
    pub async fn download_verified(
        &self,
        network: &impl Network,
        job: DownloadJob<'_>,
        verify: impl Fn(&mut File) -> io::Result<()> + Send + Sync + 'static,
    ) -> Result<(), String> {
        let verify = Verification::Custom(Arc::new(verify));
        self.download_job(
            network,
            job,
            Some(&verify),
            pending(),
            || true,
            &Arc::default(),
        )
        .await
        .map_err(|error| error.to_string())
    }

    /// Downloads one job, checking `digest` too, until `cancelled` resolves.
    ///
    /// `begin_commit` decides at the last moment whether the staged file may
    /// replace its destination, and `written` counts the bytes received.
    pub async fn download_cancellable(
        &self,
        network: &impl Network,
        job: DownloadJob<'_>,
        digest: Option<ExtraDigest>,
        cancelled: impl Future<Output = ()>,
        begin_commit: impl FnOnce() -> bool,
        written: &Arc<AtomicU64>,
    ) -> Result<(), DownloadFailure> {
        let verify = digest.map(Verification::Digest);
        self.download_job(
            network,
            job,
            verify.as_ref(),
            cancelled,
            begin_commit,
            written,
        )
        .await
    }

    pub(crate) async fn download_job(
        &self,
        network: &impl Network,
        job: DownloadJob<'_>,
        verify: Option<&Verification>,
        cancelled: impl Future<Output = ()>,
        begin_commit: impl FnOnce() -> bool,
        written: &Arc<AtomicU64>,
    ) -> Result<(), DownloadFailure> {
        let storage = self
            .storage
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let mut cancelled = std::pin::pin!(cancelled);
        let path = std::path::absolute(job.destination).map_err(|error| error.to_string())?;
        let exclusive = self.destinations.for_key(path, NonZeroUsize::MIN);
        let lease = tokio::select! {
            biased;
            () = &mut cancelled => return Err(cancelled_error()),
            lease = exclusive.acquire() => lease,
        };
        let resources = SourceResources::new(
            &self.policy,
            &self.resources,
            &self.hosts,
            &self.connection_shares,
            storage.as_ref(),
        );
        let result = until_cancelled(
            self.prepare(network, job, verify, written, &resources),
            cancelled,
        )
        .await;
        resources
            .flush()
            .await
            .map_err(|e| TransferError::Disk(e).to_string())?;
        let staged = result.ok_or_else(cancelled_error)??;
        if !begin_commit() {
            return Err(cancelled_error());
        }
        let Some(staging) = staged else { return Ok(()) };
        let destination = job.destination.to_owned();
        blocking(move || {
            let _lease = lease;
            staging.commit(&destination)
        })
        .await
        .map_err(|error| TransferError::Disk(error).to_string().into())
    }

    async fn prepare(
        &self,
        network: &impl Network,
        job: DownloadJob<'_>,
        verify: Option<&Verification>,
        written: &Arc<AtomicU64>,
        resources: &SourceResources<'_>,
    ) -> Result<Option<Staged>, DownloadFailure> {
        if already_verified(job, verify)
            .await
            .map_err(|error| error.to_string())?
        {
            return Ok(None);
        }
        if job.purpose == axlauncher_download_spi::DownloadPurpose::GameAsset {
            self.resources.connections.begin_assets();
        }
        let mut candidates = Candidates::new(job, trusted(job, verify));
        let lane = &self.lanes[crate::connections::Lane::for_purpose(job.purpose) as usize];
        candidates
            .run(resources, network, verify, written, lane)
            .await
            .map(Some)
    }
}

async fn receive_file(
    strategy: FileTransfer<'_, '_, impl Network>,
    engine: &SourceResources<'_>,
    check: Option<&Verification>,
    paused: &mut Option<AtomicFile>,
    mode: &mut TransferMode,
    wait: &mut WaitBudget,
) -> Result<Staged, TransferError> {
    let transfer = strategy.transfer;
    let job = transfer.plan.job;
    let written = strategy.written;
    if let Some(result) = engine.resume_file(&strategy, check, mode, wait).await? {
        return Ok(result);
    }
    let primary = async {
        let mut staging = receive_to_disk(strategy, job, paused, mode, wait).await?;
        verify(staging.file(), job, check).await?;
        Ok(staging)
    };
    transfer
        .compete(Box::pin(primary), check, written)
        .await
        .map(Staged::Temp)
}

async fn receive_to_disk(
    transfer: FileTransfer<'_, '_, impl Network>,
    job: DownloadJob<'_>,
    paused: &mut Option<AtomicFile>,
    mode: &mut TransferMode,
    wait: &mut WaitBudget,
) -> Result<AtomicFile, TransferError> {
    let mut staging = match paused.take() {
        Some(staging) => staging,
        None => Stage::create(job.destination).await?,
    };
    if let Err(error) = transfer
        .run(job.destination, job.size, &mut staging, mode, wait)
        .await
    {
        if matches!(mode, TransferMode::Paused(_)) {
            *paused = Some(staging);
        }
        return Err(error);
    }
    Ok(staging)
}

fn cancelled_error() -> DownloadFailure {
    DownloadFailure::Cancelled
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/engine.rs"]
mod tests;
