// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Hand owned requests and their session drivers to local executors.

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, OnceLock, mpsc as sync_mpsc};

use axlauncher_download_engine::DownloadWorkers;
use axlauncher_download_spi::{DownloadFailure, DownloadJob, DownloadPurpose, ExtraDigest};
use axlauncher_worker::Cancellation;
use tokio::sync::oneshot;

use super::{CommitGate, Route};
use crate::desktop::composition::DesktopDrivers;

static WORKERS: OnceLock<Result<DownloadWorkers<Request>, String>> = OnceLock::new();

/// One transfer with everything it needs, independent of the caller's borrows.
pub(super) struct Request {
    pub(super) drivers: DesktopDrivers,
    pub(super) route: Route,
    pub(super) job: OwnedJob,
    pub(super) digest: Option<ExtraDigest>,
    pub(super) cancel: Cancellation,
    pub(super) written: Arc<AtomicU64>,
    pub(super) reply: oneshot::Sender<Result<(), DownloadFailure>>,
    pub(super) drained: sync_mpsc::Sender<Infallible>,
    pub(super) gate: Arc<CommitGate>,
}

pub(super) struct OwnedJob {
    pub(super) sources: Vec<String>,
    pub(super) destination: PathBuf,
    pub(super) sha1: Option<String>,
    pub(super) sha1_alternatives: Vec<String>,
    pub(super) size: Option<u64>,
    pub(super) purpose: DownloadPurpose,
}

impl OwnedJob {
    pub(super) fn new(job: &DownloadJob<'_>, sources: Vec<String>) -> Self {
        Self {
            sources,
            destination: job.destination.to_owned(),
            sha1: job.sha1.map(str::to_owned),
            sha1_alternatives: job.sha1_alternatives.to_vec(),
            size: job.size,
            purpose: job.purpose,
        }
    }
}

pub(super) fn submit(request: Request) -> Result<(), DownloadFailure> {
    WORKERS
        .get_or_init(|| DownloadWorkers::start(run))
        .as_ref()
        .map_err(|error| DownloadFailure::Other(error.clone()))?
        .submit(request)
}

/// Runs one transfer until it settles, its caller cancels or the caller leaves.
async fn run(request: Request) {
    let Request {
        drivers,
        route,
        job,
        digest,
        cancel,
        written,
        mut reply,
        drained: _drained,
        gate,
    } = request;
    let result = async {
        let network = route.network(&drivers)?;
        let sources: Vec<&str> = job.sources.iter().map(String::as_str).collect();
        let job = DownloadJob {
            sources: &sources,
            destination: &job.destination,
            sha1: job.sha1.as_deref(),
            sha1_alternatives: &job.sha1_alternatives,
            size: job.size,
            purpose: job.purpose,
        };
        let cancelled = async {
            tokio::select! {
                () = cancel.cancelled() => (),
                () = reply.closed() => (),
            }
        };
        // The engine commits this file once it passes the gate. The task owns
        // the separate transition that makes its final publication irreversible.
        drivers
            .downloads()
            .download_cancellable(
                &network,
                job,
                digest,
                cancelled,
                || !cancel.is_cancelled() && gate.begin(),
                &written,
            )
            .await
    }
    .await;
    if reply.send(result).is_err() {
        tracing::debug!("a download finished after its caller left");
    }
}
