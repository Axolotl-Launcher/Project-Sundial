// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One candidate source and its resumable transfer attempt.

use std::borrow::Cow;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

use crate::stage::Staged;
use axlauncher_network_spi::{DownloadProtocol, FetchError, Network};
use axlauncher_storage::AtomicFile;

use url::{Origin, Url};

use super::SourceResources;
use crate::weighted::FileShare;
use axlauncher_download_spi::{DownloadFailure, DownloadPurpose};

use super::receive_file;
use crate::DownloadJob;
use crate::connections::Lane;
use crate::ranges::{FileTransfer, TransferMode};
use crate::retry::{Attempts, Delay, WaitBudget, cooldown_jitter};
use crate::transfer::{SmallAsset, Transfer, TransferError, TransferResources};
use crate::verify::{Verification, trusted};

#[derive(Clone, Copy)]
pub(super) struct SourcePriority {
    pub(super) delay: Duration,
    pub(super) used: bool,
    status: Option<u16>,
}

pub(super) struct Source<'a> {
    probing: bool,
    pub(super) url: Cow<'a, str>,
    origin: Option<Origin>,
    pub(super) host: Option<String>,
    attempts: Attempts,
    delay: Option<Delay>,
    cooldown_jitter: Duration,
    error: Option<TransferError>,
    mode: TransferMode,
    staging: Option<AtomicFile>,
    written: u64,
    integrity_retry_used: bool,
    exhausted: bool,
    done: bool,
}

impl<'a> Source<'a> {
    pub(super) fn new(url: Cow<'a, str>, job: DownloadJob<'_>) -> Self {
        let parsed = Url::parse(&url)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"));
        // Mirror rate limits count every request for an object, so assets
        // from a mirror keep one whole-object request.
        let whole = crate::profile::tiny(job.size)
            || job.purpose == DownloadPurpose::GameAsset && !job.sources.contains(&url.as_ref());
        Self {
            probing: false,
            url,
            origin: parsed.as_ref().map(Url::origin),
            host: parsed.as_ref().and_then(Url::host_str).map(str::to_owned),
            attempts: Attempts::default(),
            delay: None,
            cooldown_jitter: cooldown_jitter(),
            error: None,
            mode: if whole {
                TransferMode::Whole
            } else {
                TransferMode::default()
            },
            staging: None,
            written: 0,
            integrity_retry_used: false,
            exhausted: false,
            done: false,
        }
    }

    pub(super) async fn attempt(
        &mut self,
        engine: &SourceResources<'_>,
        network: &impl Network,
        job: DownloadJob<'_>,
        check: Option<&Verification>,
        wait: &mut WaitBudget,
        written: &Arc<AtomicU64>,
    ) -> Result<Staged, TransferError> {
        if self.probing || engine.remaining(&self.url) == 1 {
            self.mode = TransferMode::Whole;
            self.staging = None;
            self.written = 0;
        }
        if engine.whole_only(&self.url) {
            self.integrity_retry_used = true;
            self.mode = TransferMode::Whole;
        }
        let result = self
            .receive(engine, network, job, check, wait, written)
            .await;
        let mismatch = matches!(result, Err(TransferError::IntegrityMismatch(_)));
        if mismatch || matches!(result, Err(TransferError::InvalidResume)) {
            self.mode = TransferMode::Whole;
            let mixed = engine.isolate(&self.url);
            report_integrity(network, &self.url, mismatch && !mixed);
        }
        if result.is_err() {
            self.settle_progress(written);
        }
        result
    }

    async fn receive(
        &mut self,
        engine: &SourceResources<'_>,
        network: &impl Network,
        job: DownloadJob<'_>,
        check: Option<&Verification>,
        wait: &mut WaitBudget,
        written: &Arc<AtomicU64>,
    ) -> Result<Staged, TransferError> {
        let (Some(host), Some(origin)) = (self.host.as_ref(), self.origin.as_ref()) else {
            return Err(TransferError::Open(FetchError::Fatal(
                "invalid download URL".into(),
            )));
        };
        let profile =
            crate::profile::Profile::for_job(job, engine.policy, network.download_host(host).kind);
        let host = engine.host(host, network, job.purpose);

        let lane = Lane::for_purpose(job.purpose);

        let buffered = check.is_none().then(|| SmallAsset::for_job(job)).flatten();
        let share = self.file_share(engine, job, &profile, buffered.is_some());
        let plan = engine.plan(job, lane, trusted(job, check), profile.endgame);
        let transfer = Transfer {
            plan: &plan,
            signal: crate::watch::Signal::new(self.probing),
            resources: engine.resources,
            protocol: profile.protocol,
            network,
            source: &self.url,
            origin,
            attempts: &self.attempts,
            host: &host,
            share: share.as_ref(),
            asset: job.purpose == DownloadPurpose::GameAsset,
            lane,
        };
        written.store(self.written, Ordering::Relaxed);
        if let Some(asset) = buffered {
            return transfer
                .compete(
                    Box::pin(transfer.buffered_asset(asset, written)),
                    check,
                    written,
                )
                .await
                .map(Staged::Temp);
        }
        let strategy = FileTransfer {
            transfer: &transfer,
            parallelism: profile.parallelism,
            min_split: profile.min_split,
            has_digest: plan.trusted,
            probe_unknown: profile.probe_unknown,
            written,
        };
        receive_file(
            strategy,
            engine,
            check,
            &mut self.staging,
            &mut self.mode,
            wait,
        )
        .await
    }
    /// Registers a file that splits its ranges by the connections other files leave free.
    ///
    /// Ranged assets join HTTP/1.1 files, so the last large objects of a batch
    /// spread across connections. A buffered asset makes one request and may
    /// hedge it, which a single-connection share would block.
    fn file_share<'r>(
        &self,
        engine: &SourceResources<'r>,
        job: DownloadJob<'_>,
        profile: &crate::profile::Profile,
        buffered: bool,
    ) -> Option<FileShare<'r>> {
        let ranged_asset =
            job.purpose == DownloadPurpose::GameAsset && !matches!(self.mode, TransferMode::Whole);
        (!buffered && (profile.protocol != DownloadProtocol::Http2 || ranged_asset))
            .then(|| engine.register(job, profile.parallelism))
    }

    fn settle_progress(&mut self, written: &AtomicU64) {
        if matches!(self.mode, TransferMode::Paused(_)) {
            self.written = written.load(Ordering::Relaxed);
        } else {
            self.written = 0;
            written.store(0, Ordering::Relaxed);
        }
    }

    pub(super) async fn ready(
        &mut self,
        SourcePriority { delay, status, .. }: SourcePriority,
        wait: &mut WaitBudget,
    ) -> bool {
        if delay.is_zero() {
            return true;
        }
        if wait.allows(delay) {
            wait.wait(delay).await;
        } else {
            self.done = true;
            self.exhausted = true;
            let error = status.map_or(TransferError::RetryWaitExceeded, TransferError::CoolingDown);
            self.error.get_or_insert(error);
        }
        false
    }

    pub(super) fn prepare(
        &mut self,
        resources: &TransferResources,
        probing: bool,
    ) -> Option<SourcePriority> {
        self.probing = probing;
        if self.done {
            return None;
        }
        let server = self
            .origin
            .as_ref()
            .and_then(|origin| resources.cooldown(origin, self.cooldown_jitter));
        let local = self.delay.map_or(Duration::ZERO, Delay::remaining);
        let delay = server.map_or(local, |(_, remaining)| local.max(remaining));
        Some(SourcePriority {
            delay,
            used: self.attempts.request_count() != 0,
            status: server.map(|(status, _)| status),
        })
    }

    pub(super) fn failed(&mut self, error: TransferError) {
        let cooling = matches!(error, TransferError::CoolingDown(_));
        let retry_integrity = matches!(
            error,
            TransferError::IntegrityMismatch(_) | TransferError::InvalidResume
        ) && !std::mem::replace(&mut self.integrity_retry_used, true);
        if error.retryable() || retry_integrity || cooling {
            self.exhausted = !self.attempts.can_recover();
            self.delay = (!self.exhausted && !error.origin_throttle())
                .then(|| self.attempts.backoff(error.retry_hint()));
        } else {
            self.done = true;
            self.exhausted = matches!(
                error,
                TransferError::RangeWaitExceeded(_)
                    | TransferError::RecoveryExhausted
                    | TransferError::RangeRecoveryExhausted(_)
            );
        }
        self.done |= self.exhausted;
        if !cooling || self.error.is_none() {
            self.error = Some(error);
        }
    }

    pub(super) fn transient(&self) -> bool {
        !self.integrity_retry_used && self.error.as_ref().is_none_or(may_rescue)
    }
    pub(super) fn restart(&mut self) {
        self.attempts.reset();
        self.delay = None;
        self.done = false;
        self.exhausted = false;
    }
    pub(super) fn failure_rank(&self) -> Option<u8> {
        Some(match self.error.as_ref()? {
            TransferError::IntegrityMismatch(_) | TransferError::Invalid(_) => 4,
            TransferError::RecoveryExhausted
            | TransferError::RangeRecoveryExhausted(_)
            | TransferError::RangeWaitExceeded(_)
            | TransferError::Body(_) => 3,
            TransferError::Open(FetchError::HttpRetryable { .. }) => 2,
            TransferError::CoolingDown(_) | TransferError::RetryWaitExceeded => 0,
            _ => 1,
        })
    }

    pub(super) fn rejection(&self) -> Option<u16> {
        match self.error {
            Some(TransferError::Open(FetchError::Rejected { status, .. })) => Some(status),
            _ => None,
        }
    }

    fn is_original(&self, originals: &[&str]) -> bool {
        originals.contains(&self.url.as_ref())
    }

    fn permits_missing(&self, originals: &[&str]) -> bool {
        self.rejection() == Some(404)
            || (!self.is_original(originals)
                && !self.integrity_retry_used
                && mirror_unavailable(self.error.as_ref()))
    }

    pub(super) fn describe_failure(&self) -> String {
        let error = self.error.as_ref().expect("attempted source");
        let origin = self
            .origin
            .as_ref()
            .map_or_else(|| "invalid source".into(), Origin::ascii_serialization);
        let requests = self.attempts.request_count();
        let exhausted = if self.exhausted
            && !matches!(
                error,
                TransferError::RecoveryExhausted | TransferError::RangeRecoveryExhausted(_)
            ) {
            ", retry budget exhausted"
        } else {
            ""
        };
        format!("{error} ({origin}, {requests} requests{exhausted})")
    }
}

pub(super) fn source_failure(sources: &[Source<'_>], originals: &[&str]) -> DownloadFailure {
    // A caller can explicitly list the same URL that the mirror policy supplies.
    let missing = sources
        .iter()
        .find(|source| source.is_original(originals) && source.rejection() == Some(404));
    if let Some(missing) = missing
        && sources
            .iter()
            .all(|source| source.permits_missing(originals))
    {
        return DownloadFailure::NotFound(missing.describe_failure());
    }
    let Some(source) = sources
        .iter()
        .filter_map(|source| Some((source.failure_rank()?, source)))
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, source)| source)
    else {
        return "no download source supplied".into();
    };
    DownloadFailure::Other(source.describe_failure())
}

fn mirror_unavailable(error: Option<&TransferError>) -> bool {
    match error {
        Some(
            TransferError::RangeRecoveryExhausted(error) | TransferError::RangeWaitExceeded(error),
        ) => mirror_unavailable(Some(error)),
        Some(TransferError::CoolingDown(_) | TransferError::RetryWaitExceeded) => true,
        Some(error) => error.retryable(),
        None => false,
    }
}

fn may_rescue(error: &TransferError) -> bool {
    match error {
        TransferError::RangeRecoveryExhausted(e) | TransferError::RangeWaitExceeded(e) => {
            may_rescue(e)
        }
        TransferError::CoolingDown(_)
        | TransferError::RecoveryExhausted
        | TransferError::RetryWaitExceeded => true,
        _ => error.retryable(),
    }
}

fn report_integrity(network: &impl Network, url: &str, confirmed: bool) {
    if confirmed {
        network.observe_download(
            url,
            axlauncher_network_spi::DownloadObservation::IntegrityMismatch,
        );
    }
}
