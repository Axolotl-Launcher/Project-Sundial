// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! HTTP and protocol clients.

mod digest;
pub use digest::{verify, verify_reader, verify_reader_any};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axlauncher_network_spi::{
    DownloadBody, DownloadCandidate, DownloadProtocol, DownloadResponse, FetchError, FetchKind,
    Network, RangeRequest,
};
use axlauncher_observability::{Metrics, metric, redact_url};
use tracing::Instrument;
use url::Url;

pub mod auth;
mod dns;
pub mod download_metrics;
mod failure;
mod file_pool;
pub mod health;
pub mod metadata;
mod mirrors;
pub mod project_images;
mod race;
mod ranking;
pub use race::{cold_race, set_download_cap_active};
mod redirects;
mod transfer;

pub use dns::{DnsResolution, DohConfig, DohUpstream};
pub use mirrors::{MirrorHosts, MirrorPreference, MirrorSettings};

const METADATA_TIMEOUT: Duration = Duration::from_secs(120);

/// A network provider that has not been given a transport yet.
///
/// Replacing this with a real HTTP client is the only change a caller sees.
#[derive(Debug, Default)]
pub struct UnimplementedNetwork;

impl Network for UnimplementedNetwork {
    async fn fetch(&self, _url: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::Fatal("no transport configured".into()))
    }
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
    /// Apply the same origin admission and feedback to an alternate file transport.
    pub async fn open_tracked<T>(
        &self,
        url: &str,
        request: impl Future<Output = Result<T, FetchError>>,
    ) -> Result<T, FetchError> {
        let mirror = self.mirrors.as_ref().is_some_and(|m| m.is_mirror(url));
        let _permit = self
            .health
            .admit(url, mirror)
            .ok_or_else(|| FetchError::Retryable("origin circuit unavailable".into()))?;
        let started = Instant::now();
        let result = request.await;
        self.health
            .record(url, started.elapsed(), result.as_ref().err());
        result
    }
    /// A provider that sends every request through `client`.
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            health: Arc::default(),
            files: Arc::new(file_pool::FileClients::ready(file_pool::FileTransports {
                auto: file_pool::FilePool::single(client.clone()),
                http1: client.clone(),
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
        let factory = file_pool::ClientFactory {
            resolver: Arc::new(dns::DohResolver::new(config)?),
            user_agent: format!(
                "Axolotl-Launcher/{} ({})",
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
                .map(|client| transfer::RangeRedirect::new(host, client, allow))
            })
            .transpose()?;
        Ok(Self {
            health,
            client: file_pool::build_client(factory.builder().timeout(METADATA_TIMEOUT))?,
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

    fn alternate(&self, url: &str, kind: FetchKind) -> Option<mirrors::Alternate> {
        self.mirrors.as_ref()?.alternate(url, kind)
    }

    async fn fetch_exact(
        &self,
        url: &str,
        retry_timeout: Option<Duration>,
    ) -> Result<Vec<u8>, FetchError> {
        let started = Instant::now();
        let metrics = Metrics::global();
        metrics.counter(metric::NETWORK_REQUESTS).inc();
        let span = tracing::info_span!("network.fetch", host = %redact_url(url));
        let result = self
            .fetch_exact_inner(url, retry_timeout)
            .instrument(span)
            .await;
        metrics
            .histogram(metric::NETWORK_DURATION)
            .observe(started.elapsed());
        if result.is_err() {
            metrics.counter(metric::NETWORK_FAILURES).inc();
        }
        result
    }

    async fn fetch_exact_inner(
        &self,
        url: &str,
        retry_timeout: Option<Duration>,
    ) -> Result<Vec<u8>, FetchError> {
        self.check_target(url)?;
        let _permit = match self.mirrors.as_ref().and_then(|mirrors| {
            let parsed = Url::parse(url).ok()?;
            mirrors.buffered_quota(parsed.host_str()?)
        }) {
            Some(quota) => Some(quota.acquire().await.expect("mirror quota is never closed")),
            None => None,
        };
        let mirror = self.mirrors.as_ref().is_some_and(|m| m.is_mirror(url));
        let _admission = self
            .health
            .admit(url, mirror)
            .ok_or_else(|| FetchError::Retryable("origin circuit unavailable".into()))?;
        let sent = Instant::now();
        let response = metadata::send_api_request(self.client.get(url), retry_timeout)
            .await
            .map_err(|error| {
                FetchError::from(transfer::request_error(
                    error,
                    axlauncher_network_spi::Phase::Response,
                ))
            })
            .inspect_err(|error| self.health.record(url, sent.elapsed(), Some(error)))?;
        let elapsed = sent.elapsed();
        download_metrics::headers(url, elapsed);
        let status = response.status();
        let error = (!status.is_success()).then(|| FetchError::HttpRetryable {
            status: status.as_u16(),
            retry_after: None,
        });
        self.health.record(url, elapsed, error.as_ref());
        let bytes = response
            .bytes()
            .await
            .map_err(|error| {
                FetchError::from(transfer::request_error(
                    error,
                    axlauncher_network_spi::Phase::Body,
                ))
            })?
            .to_vec();

        if status.is_success() {
            return Ok(bytes);
        }
        Err(status_error(status, bytes))
    }
}

fn redirect_policy(allow: Option<fn(&Url) -> bool>) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if allow.is_some_and(|allow| !allow(attempt.url())) {
            return attempt.error("redirect target is outside the download policy");
        }
        redirect(attempt)
    })
}

fn redirect(attempt: reqwest::redirect::Attempt<'_>) -> reqwest::redirect::Action {
    if attempt.url().scheme() != "https"
        && attempt.previous().iter().any(|url| url.scheme() == "https")
    {
        return attempt.error("refusing to downgrade an HTTPS request");
    }
    reqwest::redirect::Policy::default().redirect(attempt)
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
        let mirror = self.alternate(url, kind).filter(|m| {
            m.preferred
                || !self
                    .mirrors
                    .as_ref()
                    .is_some_and(|mirrors| mirrors.content(url))
        });
        mirrors::fetch_alternate(url, mirror, async |source| {
            accept(self.fetch_exact(source, None).await)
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
    fn observe_download(&self, url: &str, sample: axlauncher_network_spi::DownloadObservation) {
        self.health.observe(url, sample);
    }
    fn download_estimate(&self, url: &str) -> axlauncher_network_spi::Estimate {
        let mut estimate = self.health.snapshot(url).estimate;
        estimate.empirical = self.mirrors.as_ref().is_some_and(|m| m.empirical(url));
        estimate
    }
    fn download_connection_limit(&self, host: &str) -> NonZeroUsize {
        self.mirrors.as_ref().map_or(NonZeroUsize::MAX, |mirrors| {
            mirrors.download_connection_limit(host)
        })
    }

    async fn open_download(
        &self,
        url: &str,
        protocol: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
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
        let result = self
            .open_tracked(
                url,
                transfer::open_download_inner(
                    self.files.get()?,
                    self.range_redirect.as_ref(),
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
