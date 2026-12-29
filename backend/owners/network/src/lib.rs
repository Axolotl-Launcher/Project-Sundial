// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! HTTP and protocol clients.

mod digest;
pub use digest::{verify, verify_reader, verify_reader_any};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use axlauncher_network_spi::{
    DownloadBody, DownloadCandidate, DownloadProtocol, DownloadResponse, FetchError, FetchKind,
    Network, RangeRequest,
};
use axlauncher_observability::{Metrics, metric, redact_url};
use redirects::redirect_policy;
use tokio::sync::SemaphorePermit;
use tracing::Instrument;
use url::Url;

pub mod auth;
mod dns;
pub mod download_metrics;
mod failure;
mod file_pool;
pub mod health;
pub mod metadata;
pub mod minecraft_status;
mod mirrors;
pub mod project_images;
#[path = "transfer/race.rs"]
mod race;
mod ranking;
mod redirects;
#[path = "dns/tls.rs"]
pub(crate) mod tls;
#[path = "transfer/tracked.rs"]
mod tracked;
mod transfer;

pub use dns::{DnsResolution, DohConfig, DohUpstream};
pub use metadata::UnimplementedNetwork;
pub use mirrors::{MirrorHosts, MirrorPreference, MirrorSettings};

/// Default timeout for response headers.
const DEFAULT_HEADER_TIMEOUT: std::time::Duration = Duration::from_secs(15);
/// Lower bound of the adaptive header timeout.
const MIN_HEADER_TIMEOUT: std::time::Duration = Duration::from_secs(4);
/// Upper bound of the adaptive header timeout.
const MAX_HEADER_TIMEOUT: std::time::Duration = Duration::from_secs(20);

const METADATA_TIMEOUT: Duration = Duration::from_secs(120);
static DOWNLOAD_CAP_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Pause route probing and throughput sampling while downloads are rate limited.
pub fn set_download_cap_active(active: bool) {
    DOWNLOAD_CAP_ACTIVE.store(active, Ordering::Relaxed);
}

fn download_cap_active() -> bool {
    DOWNLOAD_CAP_ACTIVE.load(Ordering::Relaxed)
}

/// An HTTP provider backed by a `reqwest::Client` supplied by the caller.
#[derive(Debug, Clone)]
pub struct ReqwestNetwork {
    health: Arc<health::Book>,
    client: reqwest::Client,
    metadata_timeout: Option<Duration>,
    files: Arc<file_pool::FileClients>,
    mirrors: Option<Arc<mirrors::Mirrors>>,
    request_policy: Option<fn(&Url) -> bool>,
    range_redirect: Option<transfer::RangeRedirect>,
}

impl ReqwestNetwork {
    /// A provider that sends every request through `client`.
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            health: Arc::default(),
            files: Arc::new(file_pool::FileClients::ready(file_pool::FileTransports {
                resolver: None,
                auto: file_pool::FilePool::single(client.clone()),
                http1: client.clone(),
                pending_http1: None,
                http2: file_pool::FilePool::single(client.clone()),
            })),
            client,
            metadata_timeout: None,
            mirrors: None,
            request_policy: None,
            range_redirect: None,
        }
    }

    /// The desktop client with bounded connection and request times.
    pub fn desktop() -> Result<Self, FetchError> {
        Self::with_doh(DohConfig::default())
    }

    /// The desktop client with the current download source preferences.
    pub fn desktop_with_mirrors(
        settings: MirrorSettings,
        dns: DnsResolution,
    ) -> Result<Self, FetchError> {
        Self::build(DohConfig::for_resolution(dns), settings, None, None)
    }

    /// Builds separate pools for metadata and file transfers with one DNS policy.
    pub fn with_doh(config: DohConfig) -> Result<Self, FetchError> {
        Self::build(config, MirrorSettings::default(), None, None)
    }

    /// A desktop client scoped to the caller's allowed origins, including redirects.
    pub fn desktop_with_download_policy(
        dns: DnsResolution,
        allow: fn(&Url) -> bool,
        range_redirect_host: Option<&'static str>,
        mut settings: MirrorSettings,
    ) -> Result<Self, FetchError> {
        settings.hosts.aliyun = None;
        settings.hosts.bmclapi = None;
        Self::build(
            DohConfig::for_resolution(dns),
            settings,
            Some(allow),
            range_redirect_host,
        )
    }

    fn build(
        config: DohConfig,
        settings: MirrorSettings,
        allow: Option<fn(&Url) -> bool>,
        range_redirect_host: Option<&'static str>,
    ) -> Result<Self, FetchError> {
        let health = health::shared();
        let mirrors = Arc::new(mirrors::Mirrors::new(settings));
        let resolver = Arc::new(dns::DohResolver::new(config)?);
        let trust = crate::tls::anchors()?;
        let factory = file_pool::ClientFactory {
            resolver: Arc::new(dns::download::FileResolver::new(resolver.clone())),
            trust,
            user_agent: format!(
                "Axolotl-2.0/{} ({})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS
            ),
            policy: redirects::Policy {
                allow,
                mirrors: mirrors.clone(),
                health: health.clone(),
            },
        };
        let range_redirect = range_redirect_host
            .zip(allow)
            .map(|(host, allow)| {
                file_pool::build_client(
                    factory
                        .builder()
                        .redirect(reqwest::redirect::Policy::none()),
                )
                .map(|client| transfer::RangeRedirect::new(host, client, allow, health.clone()))
            })
            .transpose()?;
        Ok(Self {
            health,
            client: file_pool::build_client(
                factory
                    .builder()
                    .dns_resolver(resolver)
                    .timeout(METADATA_TIMEOUT),
            )?,
            metadata_timeout: Some(METADATA_TIMEOUT),
            files: Arc::new(file_pool::FileClients::lazy(factory)),
            mirrors: Some(mirrors),
            request_policy: allow,
            range_redirect,
        })
    }

    fn check_target(&self, url: &str) -> Result<(), FetchError> {
        if let Some(allow) = self.request_policy
            && !Url::parse(url).is_ok_and(|url| {
                allow(&url)
                    || self
                        .mirrors
                        .as_ref()
                        .is_some_and(|m| m.permits_content(&url, allow))
            })
        {
            return Err(FetchError::Fatal(
                "request target is outside the download policy".into(),
            ));
        }
        Ok(())
    }

    async fn mirror_permit(
        &self,
        url: &str,
    ) -> Result<Option<SemaphorePermit<'static>>, FetchError> {
        let Some(quota) = self.mirrors.as_ref().and_then(|mirrors| {
            let parsed = Url::parse(url).ok()?;
            mirrors.buffered_quota(parsed.host_str()?)
        }) else {
            return Ok(None);
        };
        quota
            .acquire()
            .await
            .map(Some)
            .map_err(|_| FetchError::Fatal("mirror quota closed".into()))
    }
}
impl Network for ReqwestNetwork {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.fetch_with(url, FetchKind::Metadata, std::convert::identity)
            .await
    }

    async fn fetch_with<T, E>(
        &self,
        url: &str,
        kind: FetchKind,
        accept: impl Fn(Result<Vec<u8>, FetchError>) -> Result<T, E>,
    ) -> Result<T, E> {
        if matches!(kind, FetchKind::Metadata | FetchKind::UnverifiedMetadata) {
            return self.race(url, kind, accept).await;
        }
        let mirror = self.mirrors.as_ref().and_then(|mirrors| {
            mirrors
                .alternate(url, kind)
                .filter(|m| m.preferred || !mirrors.content(url))
        });
        mirrors::fetch_alternate(url, mirror, async |source| {
            accept(self.fetch_exact(source, None, &AtomicBool::default()).await)
        })
        .await
    }

    fn download_candidates(
        &self,
        originals: &[&str],
        trusted: bool,
        size: Option<u64>,
    ) -> Vec<DownloadCandidate> {
        let kind = if trusted {
            FetchKind::File
        } else {
            FetchKind::UnverifiedFile
        };
        let Some(mirrors) = &self.mirrors else {
            return originals
                .iter()
                .map(|u| DownloadCandidate::from(*u))
                .collect();
        };
        let allowed: Vec<_> = originals
            .iter()
            .copied()
            .filter(|u| {
                self.request_policy
                    .is_none_or(|allow| Url::parse(u).is_ok_and(|url| allow(&url)))
            })
            .collect();
        mirrors.candidates(&self.health, &allowed, kind, size)
    }
    const TRY_COLD_RACE: fn() -> Option<Box<dyn Send>> = || Some(Box::new(race::cold_race()?));
    const DOWNLOAD_EVENT: fn(&Self, axlauncher_network_spi::DownloadEvent) =
        |_, event| download_metrics::record(event);
    async fn preconnect(&self, url: &str, protocol: DownloadProtocol) -> bool {
        if download_cap_active()
            || self.check_target(url).is_err()
            || self.health.snapshot(url).gate != axlauncher_network_spi::Gate::Ready
        {
            return false;
        }
        let Ok(parsed) = Url::parse(url) else {
            return false;
        };
        if parsed.scheme() != "https" {
            return false;
        }
        let Ok(_permit) = self.mirror_permit(url).await else {
            return false;
        };
        self.files
            .preconnect(&parsed.origin().ascii_serialization(), protocol)
            .await
    }
    fn download_estimate(&self, url: &str) -> axlauncher_network_spi::Estimate {
        let mut estimate = self.health.snapshot(url).estimate;
        estimate.empirical = self.mirrors.as_ref().is_some_and(|m| m.empirical(url));
        estimate
    }
    fn observe_download(&self, url: &str, sample: axlauncher_network_spi::DownloadObservation) {
        self.health.observe(url, sample);
    }
    fn download_host(&self, host: &str) -> axlauncher_network_spi::DownloadHost {
        mirrors::download_host(self.mirrors.as_deref(), host)
    }

    async fn open_download(
        &self,
        url: &str,
        protocol: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        self.send_file(url, protocol, range, None).await
    }
    async fn open_attempt<E: From<FetchError>>(
        &self,
        url: &str,
        protocol: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
        generation: &std::sync::OnceLock<u64>,
        admission: impl Future<Output = Result<(), E>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, E> {
        self.files
            .prepare(
                admission,
                self.send_file(url, protocol, range, Some(generation)),
            )
            .await
    }
}

impl ReqwestNetwork {
    async fn send_file(
        &self,
        url: &str,
        protocol: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
        generation: Option<&std::sync::OnceLock<u64>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let started = Instant::now();
        let metrics = Metrics::global();
        metrics.counter(metric::NETWORK_REQUESTS).inc();
        let span = tracing::info_span!(
            "network.download",
            host = %redact_url(url),
            protocol = ?protocol
        );
        self.check_target(url)?;
        let permit = self.mirror_permit(url).await?;
        let result = self
            .open_tracked(
                url,
                generation,
                transfer::open_download_inner(
                    self.files.get()?,
                    self.range_redirect.as_ref(),
                    permit,
                    url,
                    protocol,
                    range,
                )
                .instrument(span),
            )
            .await;
        metrics
            .histogram(metric::NETWORK_DURATION)
            .observe(started.elapsed());

        if result.is_err() {
            metrics.counter(metric::NETWORK_FAILURES).inc();
        } else {
            download_metrics::headers(url, started.elapsed());
        }
        result
    }
}

/// The error a non-success response stands for.
///
/// The body travels with a client error because an API can answer "this
/// version does not exist" as a 4xx whose body says so. A server error is
/// retryable and its body is a page, not an answer, so it is not kept.
fn status_error(status: reqwest::StatusCode, body: Vec<u8>) -> FetchError {
    if status.is_client_error() {
        return FetchError::Rejected {
            status: status.as_u16(),
            body,
        };
    }
    FetchError::Retryable(format!("HTTP {status}"))
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/lib.rs"]
mod tests;

fn header_timeout(estimate: Option<Duration>) -> Duration {
    estimate.map_or(DEFAULT_HEADER_TIMEOUT, |t| {
        (t * 4).clamp(MIN_HEADER_TIMEOUT, MAX_HEADER_TIMEOUT)
    })
}
