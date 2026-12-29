// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Duration, FetchError, Network, Transfer, TransferError};

/// Grace period for sampling transfer headers.
const SAMPLE_HEADER_GRACE: std::time::Duration = Duration::from_millis(1500);

impl<Net: Network> Transfer<'_, Net> {
    pub(super) async fn with_deadline<T>(
        &self,
        attempt: impl Future<Output = Result<T, TransferError>>,
        message: &'static str,
    ) -> Result<T, TransferError> {
        let size = self.plan.job.size;
        if let Some(bytes) = size.filter(|_| crate::profile::tiny(size) && self.hedges_allowed()) {
            let deadline = Duration::from_secs(bytes.div_ceil(32 * 1024).max(8));
            return timed(&self.signal, attempt, deadline, || self.timeout(message)).await?;
        }
        attempt.await
    }

    pub(super) async fn await_headers<T>(
        &self,
        request: impl Future<Output = T>,
    ) -> Result<T, TransferError> {
        if self.signal.probing
            && self.hedges_allowed()
            && self.network.download_estimate(self.source).cold_loss
        {
            let timeout = || self.timeout("asset sample timed out");
            return timed(&self.signal, request, SAMPLE_HEADER_GRACE, timeout).await;
        }
        Ok(request.await)
    }
    fn timeout(&self, message: &str) -> TransferError {
        if let Some(&generation) = self.signal.generation.get() {
            self.network.observe_download(
                self.source,
                axlauncher_network_spi::DownloadObservation::AttemptTimeout(generation),
            );
        }
        let phase = if self.signal.has_headers() {
            axlauncher_network_spi::Phase::Body
        } else {
            axlauncher_network_spi::Phase::Response
        };
        let error = FetchError::Transport {
            kind: axlauncher_network_spi::TransportFailure::Timeout(phase),
            detail: message.into(),
        };
        if self.signal.dispatched() {
            self.transport_error(&error);
        }
        TransferError::Body(error)
    }
}

// The request polls its own send admission. It can publish a health generation
// while still queued, so arm the timer only once sending is allowed.
async fn timed<T, E>(
    signal: &crate::watch::Signal,
    request: impl Future<Output = T>,
    duration: Duration,
    timeout: impl Fn() -> E,
) -> Result<T, E> {
    use std::task::Poll;
    let mut request = std::pin::pin!(request);
    let mut timer = std::pin::pin!(None::<tokio::time::Sleep>);
    std::future::poll_fn(|cx| {
        if let Poll::Ready(result) = request.as_mut().poll(cx) {
            return Poll::Ready(Ok(result));
        }
        if timer.is_none()
            && let Some(sent) = signal.sent_at()
        {
            timer.set(Some(tokio::time::sleep_until(sent + duration)));
        }
        let Some(alarm) = timer.as_mut().as_pin_mut() else {
            return Poll::Pending;
        };
        alarm.poll(cx).map(|()| Err(timeout()))
    })
    .await
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/transfer/deadline.rs"]
mod tests;
