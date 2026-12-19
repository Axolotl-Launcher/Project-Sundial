// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Duration, FetchError, Network, Transfer, TransferError};
impl<Net: Network> Transfer<'_, Net> {
    pub(super) async fn with_deadline<T>(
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

    pub(super) async fn await_headers<T>(
        &self,
        request: impl Future<Output = T>,
    ) -> Result<T, TransferError> {
        if self.signal.probing
            && self.hedges_allowed()
            && self.network.download_estimate(self.source).cold_loss
        {
            return tokio::time::timeout(Duration::from_millis(1500), request)
                .await
                .map_err(|_| self.timeout("asset sample timed out"));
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
