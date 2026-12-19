// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::{NonZeroU64, NonZeroUsize};

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axlauncher_download_spi::DEFAULT_CONCURRENCY;
use axlauncher_network_spi::{
    ByteRange, DownloadBody, DownloadProtocol, DownloadResponse, FetchError, Network, RangeRequest,
    ResponseRange,
};

use url::Origin;

use crate::connections::{ConnectionLease, Connections, Lane};
use crate::resources::{BUFFER_BYTES, Bandwidth, Lease, Quota};
use crate::retry::{Attempts, Cooldowns};
use crate::stage::Stage;
use crate::weighted::{FileShare, ShareLease};

mod validator;
pub(crate) use validator::RangeValidator;
mod segment;
mod small_asset;
pub(crate) use segment::{CopyResult, SegmentActivity};
pub(crate) use small_asset::SmallAsset;

pub(crate) struct TransferResources {
    pub(crate) connections: Connections,
    asset_requests: Quota,
    pub(crate) hedges: crate::resources::Hedges,
    pub(crate) cold_hosts: crate::resources::Quotas<String>,
    pub(crate) mirror_hedges: crate::resources::Quotas<String>,
    pub(crate) rates: [crate::watch::Rates; 4],
    buffers: Quota,
    bandwidth: Bandwidth,
    bytes_received: AtomicU64,
    resumed_bytes: AtomicU64,
    cooldowns: Cooldowns,
}

impl TransferResources {
    pub(crate) fn new(
        connections: NonZeroUsize,
        buffer_bytes: NonZeroUsize,
        rate: Option<NonZeroU64>,
    ) -> Self {
        let slots = (buffer_bytes.get() / BUFFER_BYTES).max(1);
        Self {
            connections: {
                let slots = Connections::new(connections);
                slots.set_rate(rate);
                slots
            },
            asset_requests: Quota::new(
                NonZeroUsize::new(DEFAULT_CONCURRENCY).unwrap_or(NonZeroUsize::MIN),
            ),
            cold_hosts: crate::resources::Quotas::default(),
            mirror_hedges: crate::resources::Quotas::default(),
            rates: Default::default(),
            hedges: crate::resources::Hedges::default(),
            buffers: Quota::new(NonZeroUsize::new(slots).unwrap()),
            bandwidth: Bandwidth::new(rate),
            bytes_received: AtomicU64::new(0),
            resumed_bytes: AtomicU64::new(0),
            cooldowns: Cooldowns::default(),
        }
    }

    pub(crate) fn endgame(&self, lane: Lane) -> bool {
        self.connections.endgame(lane)
    }
    fn transport_error(&self, error: &FetchError) {
        if matches!(error, FetchError::Transport { .. }) {
            self.connections
                .observe(crate::connections::Sample::Failure);
        }
    }
    pub(crate) fn limited(&self) -> bool {
        self.bandwidth.is_limited()
    }
    pub(crate) fn connection_usage(&self) -> (usize, usize, usize) {
        self.connections.usage()
    }
    pub(crate) fn set_connection_limit(&self, limit: NonZeroUsize) {
        self.connections.set_limit(limit);
    }
    pub(crate) fn set_speed_limit(&self, limit: Option<NonZeroU64>) {
        self.bandwidth.set_limit(limit);
        self.connections.set_rate(limit);
    }
    pub(crate) fn bytes_received(&self) -> u64 {
        self.bytes_received.load(Ordering::Relaxed)
    }
    pub(crate) fn resumed_bytes(&self) -> u64 {
        self.resumed_bytes.load(Ordering::Relaxed)
    }
    pub(crate) fn record_resumed(&self, bytes: u64) {
        self.resumed_bytes.fetch_add(bytes, Ordering::Relaxed);
    }
    pub(crate) fn cooldown(&self, origin: &Origin, grace: Duration) -> Option<(u16, Duration)> {
        self.cooldowns.remaining(origin, grace)
    }
}

pub(crate) struct Transfer<'a, Net> {
    pub(crate) plan: &'a Plan<'a>,
    pub(crate) signal: crate::watch::Signal,
    pub(crate) resources: &'a TransferResources,
    pub(crate) protocol: DownloadProtocol,
    pub(crate) network: &'a Net,
    pub(crate) source: &'a str,
    pub(crate) origin: &'a Origin,
    pub(crate) attempts: &'a Attempts,
    pub(crate) host: &'a Quota,
    pub(crate) share: Option<&'a FileShare<'a>>,
    pub(crate) asset: bool,
    pub(crate) lane: Lane,
}

mod error;
pub(crate) use error::TransferError;
pub(crate) struct Connection<'a, Body> {
    pub(crate) response: DownloadResponse<Body>,
    // Closes the response body before admitting another request.
    _admission: Admission<'a>,
}

/// The connection capacity one request holds from dispatch until its body closes.
pub(crate) struct Admission<'a> {
    _host: Lease,
    _global: ConnectionLease<'a>,
    _asset: Option<Lease>,
    _share: Option<ShareLease<'a>>,
}

impl<Net: Network> Transfer<'_, Net> {
    pub(crate) fn hedges_allowed(&self) -> bool {
        !self.resources.limited() && tokio::runtime::Handle::try_current().is_ok()
    }
    pub(crate) async fn whole(
        &self,
        mut connection: Connection<'_, impl DownloadBody>,
        stage: &Stage,
    ) -> Result<(), TransferError> {
        if connection.response.range.is_some() {
            return Err(TransferError::Invalid(
                "unsolicited partial download".into(),
            ));
        }
        if let Some(share) = self.share {
            share.set_remaining(None);
        }
        let activity = SegmentActivity::whole();
        self.copy_body(&mut connection.response.body, stage, &activity, None)
            .await
    }

    pub(crate) async fn open_whole(
        &self,
        stage: &Stage,
        recovery: bool,
    ) -> Result<(), TransferError> {
        if let Some(share) = self.share {
            share.set_remaining(None);
            share.set_width(1);
        }
        let admission = self.admit(recovery, None).await?;
        let attempt = async {
            let connection = self.dispatch(admission, None).await?;
            self.whole(connection, stage).await
        };
        self.with_deadline(attempt, "file transfer timed out").await
    }

    async fn with_deadline<T>(
        &self,
        attempt: impl Future<Output = Result<T, TransferError>>,
        message: &'static str,
    ) -> Result<T, TransferError> {
        let size = self.plan.job.size;
        if let Some(bytes) = size.filter(|_| crate::profile::tiny(size) && self.hedges_allowed()) {
            let deadline = Duration::from_secs(bytes.div_ceil(32 * 1024).max(8));
            return tokio::time::timeout(deadline, attempt)
                .await
                .map_err(|_| self.timeout(message))?;
        }
        attempt.await
    }

    fn timeout(&self, message: &str) -> TransferError {
        self.network.observe_download(
            self.source,
            axlauncher_network_spi::DownloadObservation::AttemptTimeout,
        );
        let phase = if self.signal.has_headers() {
            axlauncher_network_spi::Phase::Body
        } else {
            axlauncher_network_spi::Phase::Response
        };
        let error = FetchError::Transport {
            kind: axlauncher_network_spi::TransportFailure::Timeout(phase),
            detail: message.into(),
        };
        self.resources.transport_error(&error);
        TransferError::Body(error)
    }
    pub(crate) async fn open(
        &self,
        range: Option<RangeRequest<'_>>,
        recovery: bool,
        activity: Option<&SegmentActivity>,
    ) -> Result<Connection<'_, impl DownloadBody>, TransferError> {
        let admission = self.admit(recovery, activity).await?;
        self.dispatch(admission, range).await
    }

    /// Waits for every quota the request needs and charges its retry budget.
    pub(crate) async fn admit(
        &self,
        recovery: bool,
        activity: Option<&SegmentActivity>,
    ) -> Result<Admission<'_>, TransferError> {
        self.check_cooldown()?;
        let share = match self.share {
            Some(share) => Some(share.acquire().await),
            None => None,
        };
        let host = self.host.acquire().await;
        let asset = if self.asset {
            Some(self.resources.asset_requests.acquire().await)
        } else {
            None
        };
        let global = self.resources.connections.acquire(self.lane).await;
        self.check_cooldown()?;
        if recovery && !self.attempts.dispatch_recovery() {
            return Err(TransferError::RecoveryExhausted);
        }
        if let Some(activity) = activity {
            activity.mark_dispatched();
        }
        Ok(Admission {
            _host: host,
            _global: global,
            _asset: asset,
            _share: share,
        })
    }

    pub(crate) async fn dispatch<'s>(
        &'s self,
        admission: Admission<'s>,
        range: Option<RangeRequest<'_>>,
    ) -> Result<Connection<'s, impl DownloadBody>, TransferError> {
        if self.plan.budget.excluded(self.source) {
            return Err(TransferError::Invalid(
                "source rejected for this file".into(),
            ));
        }
        self.signal.sent();
        if !self.plan.budget.reserve(self.source) {
            return Err(TransferError::RecoveryExhausted);
        }
        self.attempts.record_request();
        let response = Box::pin(
            self.network
                .open_download(self.source, self.protocol, range),
        )
        .await
        .map_err(|error| {
            self.resources.transport_error(&error);
            self.resources
                .cooldowns
                .observe(self.origin, &error, self.attempts);
            TransferError::Open(error)
        })?;
        self.signal.received();
        Ok(Connection {
            response,
            _admission: admission,
        })
    }

    pub(crate) fn observe_tail_failure(&self, error: &TransferError) {
        if let TransferError::Body(error) = error {
            self.resources
                .cooldowns
                .observe(self.origin, error, self.attempts);
        }
    }

    fn check_cooldown(&self) -> Result<(), TransferError> {
        if let Some((status, _)) = self.resources.cooldown(self.origin, Duration::ZERO) {
            return Err(TransferError::CoolingDown(status));
        }
        Ok(())
    }

    pub(crate) async fn open_for_range(
        &self,
        range: ByteRange,
        tag: Option<&[u8]>,
        recovery: bool,
        activity: Option<&SegmentActivity>,
    ) -> Result<Connection<'_, impl DownloadBody>, TransferError> {
        self.open(
            Some(RangeRequest {
                interval: range,
                if_range: tag,
            }),
            recovery,
            activity,
        )
        .await
        .map_err(|error| match error {
            TransferError::Open(FetchError::Rejected {
                status: 206 | 416, ..
            }) => TransferError::RangeUnavailable,
            other => other,
        })
    }

    pub(crate) async fn segment<Body: DownloadBody>(
        &self,
        stage: &Stage,
        total: u64,
        validator: Option<&RangeValidator>,
        recovery: bool,
        activity: &SegmentActivity,
        initial: Option<Connection<'_, Body>>,
    ) -> Result<(), TransferError> {
        let interval = activity.request();
        let expected = ResponseRange { interval, total };
        if let Some(connection) = initial {
            return self
                .copy_segment(stage, expected, validator, activity, connection)
                .await;
        }
        let tag = validator.map(RangeValidator::tag);
        let connection = self
            .open_for_range(interval, tag, recovery, Some(activity))
            .await?;
        self.copy_segment(stage, expected, validator, activity, connection)
            .await
    }

    pub(crate) fn check_total(&self, actual: u64, expected: u64) -> Result<(), TransferError> {
        if actual != expected && self.plan.trusted {
            self.plan.budget.exclude(self.source);
            return Err(TransferError::Invalid(
                "source reported a conflicting file length".into(),
            ));
        }
        Ok(())
    }
    pub(crate) async fn copy_segment(
        &self,
        stage: &Stage,
        expected: ResponseRange,
        validator: Option<&RangeValidator>,
        activity: &SegmentActivity,
        mut connection: Connection<'_, impl DownloadBody>,
    ) -> Result<(), TransferError> {
        let response = &mut connection.response;
        if let Some(range) = response.range {
            self.check_total(range.total, expected.total)?;
        }
        if response.range != Some(expected)
            || !validator
                .is_none_or(|validator| validator.matches(response.representation.as_ref()))
        {
            return Err(TransferError::RangeUnavailable);
        }
        self.copy_body(
            &mut response.body,
            stage,
            activity,
            Some(expected.interval.start),
        )
        .await
    }
}
mod budget;
mod copy;
pub(crate) use budget::Budget;

pub(crate) struct Plan<'a> {
    pub(crate) job: crate::DownloadJob<'a>,
    pub(crate) trusted: bool,
    pub(crate) endgame: bool,
    pub(crate) hosts: &'a crate::resources::Quotas<String>,
    pub(crate) limit: NonZeroUsize,
    pub(crate) shares: &'a crate::weighted::WeightedConnections,
    pub(crate) budget: &'a Budget,
}
