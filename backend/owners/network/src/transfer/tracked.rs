// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Duration, FetchError, health::Permit};
pub(crate) struct TrackedBody<B> {
    body: B,
    permit: Option<Permit>,
    ttfb: Duration,
}

impl<B> TrackedBody<B> {
    pub(crate) fn new(body: B, mut permit: Permit, ttfb: Duration) -> Self {
        permit.headers(ttfb);
        Self {
            body,
            permit: Some(permit),
            ttfb,
        }
    }
}

impl<B: axlauncher_network_spi::DownloadBody> axlauncher_network_spi::DownloadBody
    for TrackedBody<B>
{
    async fn next_chunk(&mut self) -> Result<Option<bytes::Bytes>, FetchError> {
        let result = self.body.next_chunk().await;
        // A cancelled hedge drops its permit without recording a success.
        if !matches!(result, Ok(Some(_)))
            && let Some(permit) = self.permit.take()
        {
            permit.record(self.ttfb, result.as_ref().err());
        }
        result
    }
}

use axlauncher_network_spi::{DownloadBody, DownloadResponse};
impl crate::ReqwestNetwork {
    /// Apply the same origin admission and feedback to an alternate file transport.
    pub async fn open_tracked<T: DownloadBody>(
        &self,
        url: &str,
        generation: Option<&std::sync::OnceLock<u64>>,
        request: impl Future<Output = Result<DownloadResponse<T>, FetchError>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let mirror = self.mirrors.as_ref().is_some_and(|m| m.is_mirror(url));
        let permit = self
            .health
            .admit(url, mirror)
            .ok_or_else(|| FetchError::Retryable("origin circuit unavailable".into()))?;
        let started = std::time::Instant::now();
        if let Some(sent) = generation {
            sent.get_or_init(|| permit.generation());
        }
        let timeout = crate::header_timeout(self.health.snapshot(url).estimate.ttfb);
        let result = tokio::time::timeout(timeout, request)
            .await
            .unwrap_or_else(|_| {
                Err(FetchError::Transport {
                    kind: axlauncher_network_spi::TransportFailure::Timeout(
                        axlauncher_network_spi::Phase::Response,
                    ),
                    detail: "download response timed out".into(),
                })
            });
        let elapsed = started.elapsed();
        let response = result.inspect_err(|error| permit.record(elapsed, Some(error)))?;
        Ok(DownloadResponse {
            length: response.length,
            range: response.range,
            representation: response.representation,
            body: TrackedBody::new(response.body, permit, elapsed),
        })
    }
}
