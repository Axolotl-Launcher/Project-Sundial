// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Buffered objects are verified before staging.
use std::io::Write;
use std::path::Path;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axlauncher_download_spi::DownloadJob;

use axlauncher_network_spi::{DownloadBody, FetchError, Network};
use axlauncher_storage::AtomicFile;

use super::{Admission, Transfer, TransferError};
use crate::blocking::blocking;
use crate::resources::{BUFFER_BYTES, Lease};

type BufferedBytes = (Vec<u8>, Lease);

/// The time an admitted attempt may take, excluding its wait for connection capacity.
const ATTEMPT_DEADLINE: Duration = Duration::from_secs(8);

pub(crate) struct SmallAsset<'a> {
    destination: &'a Path,
    sha1: &'a str,
    size: usize,
    strict: bool,
}

impl<'a> SmallAsset<'a> {
    pub(crate) fn for_job(job: DownloadJob<'a>) -> Option<Self> {
        if !job.sha1_alternatives.is_empty() {
            return None;
        }
        let size = usize::try_from(job.size?).ok()?;
        (size <= BUFFER_BYTES).then_some(Self {
            destination: job.destination,
            sha1: job.sha1?,
            size,
            strict: job.purpose == axlauncher_download_spi::DownloadPurpose::GameAsset,
        })
    }

    fn integrity_error(&self, reason: &str) -> TransferError {
        TransferError::IntegrityMismatch(format!("{reason} for {}", self.destination.display()))
    }

    fn require_size(&self, matches: bool) -> Result<(), TransferError> {
        (!self.strict || matches)
            .then_some(())
            .ok_or_else(|| self.integrity_error("size mismatch"))
    }
}

impl<Net: Network> Transfer<'_, Net> {
    pub(crate) async fn buffered_asset(
        &self,
        asset: SmallAsset<'_>,
        received: &AtomicU64,
    ) -> Result<AtomicFile, TransferError> {
        let admission = self.admit(self.attempts.request_count() != 0, None).await?;
        let buffer = self.resources.buffers.acquire().await;
        let attempt = self.receive_asset(admission, buffer, &asset, received);
        let (bytes, buffer) = if self.hedges_allowed() {
            within_deadline(attempt).await?
        } else {
            attempt.await?
        };
        received.store(bytes.len() as u64, Ordering::Relaxed);
        let destination = asset.destination.to_owned();
        blocking(move || {
            let _buffer = buffer;
            let mut staging = AtomicFile::new(&destination)?;
            staging.file().write_all(&bytes)?;
            Ok(staging)
        })
        .await
        .map_err(TransferError::Disk)
    }

    async fn receive_asset(
        &self,
        admission: Admission<'_>,
        buffer: Lease,
        asset: &SmallAsset<'_>,
        received: &AtomicU64,
    ) -> Result<BufferedBytes, TransferError> {
        let mut connection = self.dispatch(admission, None).await?;
        if connection.response.range.is_some() {
            return Err(TransferError::Invalid(
                "unsolicited partial download".into(),
            ));
        }
        asset.require_size(
            connection
                .response
                .length
                .is_none_or(|length| length == asset.size as u64),
        )?;
        let bytes = self
            .read_asset(&mut connection.response.body, asset, received)
            .await?;
        Ok((bytes, buffer))
    }

    async fn read_asset(
        &self,
        body: &mut impl DownloadBody,
        asset: &SmallAsset<'_>,
        received: &AtomicU64,
    ) -> Result<Vec<u8>, TransferError> {
        let mut bytes = Vec::with_capacity(asset.size);
        while let Some(chunk) = body
            .next_chunk()
            .await
            .inspect_err(|error| self.resources.transport_error(error))
            .map_err(TransferError::Body)?
        {
            self.resources
                .bytes_received
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
            (chunk.len() <= BUFFER_BYTES - bytes.len())
                .then_some(())
                .ok_or_else(|| asset.integrity_error("buffered response too large"))?;
            asset.require_size(chunk.len() <= asset.size.saturating_sub(bytes.len()))?;
            self.resources.bandwidth.acquire(chunk.len()).await;
            self.signal
                .bytes
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
            bytes.extend_from_slice(&chunk);
            received.store(bytes.len() as u64, Ordering::Relaxed);
        }
        asset.require_size(bytes.len() == asset.size)?;
        if !axlauncher_network::verify(&bytes, asset.sha1) {
            return Err(asset.integrity_error("SHA-1 mismatch"));
        }
        self.resources
            .connections
            .observe(crate::connections::Sample::Complete(true));
        Ok(bytes)
    }
}

async fn within_deadline(
    attempt: impl Future<Output = Result<BufferedBytes, TransferError>>,
) -> Result<BufferedBytes, TransferError> {
    tokio::time::timeout(ATTEMPT_DEADLINE, attempt)
        .await
        .unwrap_or_else(|_| {
            Err(TransferError::Body(FetchError::Retryable(
                "asset transfer timed out".into(),
            )))
        })
}
