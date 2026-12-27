// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Buffered objects are verified before staging.
use std::io::Write;
use std::path::Path;

use std::sync::atomic::{AtomicU64, Ordering};

use axlauncher_download_spi::DownloadJob;

use axlauncher_network_spi::{DownloadBody, Network};
use axlauncher_storage::AtomicFile;

use super::{Admission, Transfer, TransferError};
use crate::blocking::blocking;
use crate::resources::{BUFFER_BYTES, Lease};

type BufferedBytes = (Vec<u8>, Lease);

pub(crate) struct SmallAsset<'a> {
    destination: &'a Path,
    sha1: &'a str,
    size: usize,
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
        })
    }

    fn integrity_error(&self, reason: &str) -> TransferError {
        TransferError::IntegrityMismatch(format!("{reason} for {}", self.destination.display()))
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
        let (bytes, buffer) = self
            .with_deadline(attempt, "asset transfer timed out")
            .await?;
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
            .inspect_err(|error| self.transport_error(error))
            .map_err(TransferError::Body)?
        {
            self.resources
                .bytes_received
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
            (chunk.len() <= BUFFER_BYTES - bytes.len())
                .then_some(())
                .ok_or_else(|| asset.integrity_error("buffered response too large"))?;
            self.resources.bandwidth.acquire(chunk.len()).await;
            self.signal
                .bytes
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
            bytes.extend_from_slice(&chunk);
            received.store(bytes.len() as u64, Ordering::Relaxed);
        }
        if !axlauncher_network::verify(&bytes, asset.sha1) {
            return Err(asset.integrity_error("SHA-1 mismatch"));
        }
        self.resources
            .connections
            .observe(crate::connections::Sample::Complete(true));
        Ok(bytes)
    }
}
