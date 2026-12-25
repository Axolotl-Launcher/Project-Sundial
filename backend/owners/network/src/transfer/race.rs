// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Only a response accepted by the caller can settle a race.
use super::{ReqwestNetwork, download_metrics, metadata, status_error, transfer};
use axlauncher_network_spi::{
    DownloadObservation, FetchError, FetchKind, Gate, Phase, Tier, TransportFailure,
};
use axlauncher_observability::{Metrics, metric, redact_url};
use std::time::Instant;
use std::{
    pin::pin,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::time::{sleep, timeout};
use tracing::Instrument;
use url::Url;

impl ReqwestNetwork {
    pub(super) async fn mirror_permit(
        &self,
        url: &str,
    ) -> Result<Option<tokio::sync::SemaphorePermit<'static>>, FetchError> {
        Ok(
            match self.mirrors.as_ref().and_then(|mirrors| {
                let parsed = Url::parse(url).ok()?;
                mirrors.buffered_quota(parsed.host_str()?)
            }) {
                Some(quota) => Some(
                    quota
                        .acquire()
                        .await
                        .map_err(|_| FetchError::Fatal("mirror quota closed".into()))?,
                ),
                None => None,
            },
        )
    }
    pub(super) async fn fetch_exact(
        &self,
        url: &str,
        retry_timeout: Option<Duration>,
        started_request: &AtomicBool,
    ) -> Result<Vec<u8>, FetchError> {
        let started = Instant::now();
        let metrics = Metrics::global();
        metrics.counter(metric::NETWORK_REQUESTS).inc();
        let span = tracing::info_span!("network.fetch", host = %redact_url(url));
        let result = self
            .fetch_exact_inner(url, retry_timeout, started_request)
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
        started_request: &AtomicBool,
    ) -> Result<Vec<u8>, FetchError> {
        self.check_target(url)?;
        let _permit = self.mirror_permit(url).await?;
        let mirror = self.mirrors.as_ref().is_some_and(|m| m.is_mirror(url));
        let admission = self
            .health
            .admit(url, mirror)
            .ok_or_else(|| FetchError::Retryable("origin circuit unavailable".into()))?;
        started_request.store(true, Ordering::Relaxed);
        let sent = Instant::now();
        let response = metadata::send_api_request(self.client.get(url), retry_timeout)
            .await
            .map_err(|error| {
                FetchError::from(transfer::request_error(
                    error,
                    axlauncher_network_spi::Phase::Response,
                ))
            })
            .inspect_err(|error| admission.record(sent.elapsed(), Some(error)))?;
        let elapsed = sent.elapsed();
        download_metrics::headers(url, elapsed);
        let status = response.status();
        let error = (!status.is_success()).then(|| FetchError::HttpRetryable {
            status: status.as_u16(),
            retry_after: response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .map(|_| Duration::ZERO),
        });
        let bytes = response.bytes().await.map_err(|error| {
            FetchError::from(transfer::request_error(
                error,
                axlauncher_network_spi::Phase::Body,
            ))
        });
        admission.record(elapsed, bytes.as_ref().err().or(error.as_ref()));
        let bytes = bytes?.to_vec();

        if status.is_success() {
            return Ok(bytes);
        }
        Err(status_error(status, bytes))
    }
}
static CAPPED: AtomicBool = AtomicBool::new(false);
static COLD: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

pub fn set_download_cap_active(active: bool) {
    CAPPED.store(active, Ordering::Relaxed);
}
pub(super) fn download_cap_active() -> bool {
    CAPPED.load(Ordering::Relaxed)
}
pub fn cold_race() -> Option<tokio::sync::SemaphorePermit<'static>> {
    COLD.try_acquire().ok()
}

impl ReqwestNetwork {
    pub(super) async fn race<T, E>(
        &self,
        url: &str,
        kind: FetchKind,
        accept: impl Fn(Result<Vec<u8>, FetchError>) -> Result<T, E>,
    ) -> Result<T, E> {
        let Some(mirrors) = &self.mirrors else {
            return accept(
                self.fetch_exact(url, self.metadata_timeout, &AtomicBool::default())
                    .await,
            );
        };
        let retries =
            if kind == FetchKind::UnverifiedMetadata && mirrors.alternate(url, kind).is_none() {
                2
            } else {
                1
            };
        let run = rounds(
            &self.health,
            url,
            kind,
            async |source, sent| accept(self.fetch_exact(source, None, sent).await),
            mirrors,
            retries,
        );

        timeout(Duration::from_secs(30), run)
            .await
            .unwrap_or_else(|_| {
                accept(Err(FetchError::Transport {
                    kind: TransportFailure::Timeout(Phase::Response),
                    detail: "metadata deadline exceeded".into(),
                }))
            })
    }
}
async fn rounds<T, E>(
    health: &super::health::Book,
    url: &str,
    kind: FetchKind,
    fetch: impl AsyncFn(&str, &AtomicBool) -> Result<T, E>,
    mirrors: &super::mirrors::Mirrors,
    retries: u8,
) -> Result<T, E> {
    let mut round = 0;
    loop {
        let items = mirrors.candidates(health, &[url], kind, Some(0));
        let mut ready = items
            .iter()
            .filter(|c| c.tier == Tier::Primary && !matches!(c.gate, Gate::Open(_)));
        let first = ready.next().map_or(url, |c| c.url.as_str());
        let second = ready.next().map(|c| c.url.as_str());
        let estimate = health.snapshot(first).estimate.ttfb;
        let delay = estimate.map_or(Duration::from_millis(250), |d| {
            (d * 2).clamp(Duration::from_millis(300), Duration::from_millis(1500))
        });
        let result = stagger(first, second, delay, estimate.is_none(), &fetch, |loser| {
            health.observe(loser, DownloadObservation::LostRace)
        })
        .await;
        if result.is_ok() || round == retries {
            return result;
        }
        round += 1;
        sleep(Duration::from_millis(500)).await;
    }
}

async fn stagger<T, E>(
    first: &str,
    second: Option<&str>,
    delay: Duration,
    cold: bool,
    fetch: impl AsyncFn(&str, &AtomicBool) -> Result<T, E>,
    lost: impl Fn(&str),
) -> Result<T, E> {
    let sent = AtomicBool::default();
    let alternate = AtomicBool::default();
    let Some(second) = second else {
        return fetch(first, &sent).await;
    };
    let mut primary = pin!(fetch(first, &sent));
    tokio::select! {
        biased;
        result = &mut primary => return match result {
            Ok(value) => Ok(value),
            Err(error) => fetch(second, &alternate).await.map_err(|_| error),
        },
        () = sleep(delay) => {}
    }
    let permit = cold.then(cold_race);
    if download_cap_active() || matches!(permit, Some(None)) {
        return match primary.await {
            Ok(v) => Ok(v),
            Err(e) => fetch(second, &alternate).await.map_err(|_| e),
        };
    }
    let mut backup = pin!(fetch(second, &alternate));
    tokio::select! {
        biased;
        result = &mut primary => match result {
            Ok(value) => { if alternate.load(Ordering::Relaxed) { lost(second); } Ok(value) },
            Err(error) => backup.await.map_err(|_| error),
        },
        result = &mut backup => match result {
            Ok(value) => { if sent.load(Ordering::Relaxed) { lost(first); } Ok(value) },
            Err(_) => primary.await,
        },
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/network/src/race.rs"]
mod tests;
