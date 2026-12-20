// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{SegmentActivity, Transfer, TransferError};
use crate::{
    resources::{BUFFER_BYTES, Lease},
    stage::Stage,
};
use axlauncher_network_spi::{DownloadBody, FetchError, Network};
use bytes::Bytes;
use std::sync::{Arc, atomic::Ordering};
impl<Net: Network> Transfer<'_, Net> {
    pub(super) async fn copy_body(
        &self,
        body: &mut impl DownloadBody,
        stage: &Stage,
        activity: &SegmentActivity,
        offset: Option<u64>,
    ) -> Result<(), TransferError> {
        let started = tokio::time::Instant::now();
        let start = offset.unwrap_or_default();
        let mut position = start;
        while !activity.reached(position)
            && let Some((chunk, buffer)) = self.read(body).await.map_err(TransferError::Body)?
        {
            self.write_chunk(stage, &mut position, chunk, activity, Arc::new(buffer))
                .await?;
        }
        if !self.resources.bandwidth.is_limited() {
            let bytes = position - start;
            let active = started.elapsed();
            self.resources.rates[crate::profile::rate_group(self.plan.job.purpose)]
                .completed(bytes, active);
            self.network.observe_download(
                self.source,
                axlauncher_network_spi::DownloadObservation::Throughput { bytes, active },
            );
        }
        self.resources
            .connections
            .observe(crate::connections::Sample::Complete(crate::profile::tiny(
                self.plan.job.size,
            )));
        if offset.is_some() {
            activity.ended(position)
        } else {
            Ok(())
        }
    }

    async fn read(
        &self,
        body: &mut impl DownloadBody,
    ) -> Result<Option<(Bytes, Lease)>, FetchError> {
        let buffer = self.resources.buffers.acquire().await;
        let chunk = body
            .next_chunk()
            .await
            .inspect_err(|error| self.transport_error(error))?;
        Ok(chunk.map(|chunk| (chunk, buffer)))
    }

    async fn write_chunk(
        &self,
        stage: &Stage,
        position: &mut u64,
        chunk: Bytes,
        activity: &SegmentActivity,
        buffer: Arc<Lease>,
    ) -> Result<(), TransferError> {
        let length = chunk.len() as u64;
        self.signal.bytes.fetch_add(length, Ordering::Relaxed);
        self.resources
            .connections
            .observe(crate::connections::Sample::Bytes(length));
        self.resources
            .bytes_received
            .fetch_add(length, Ordering::Relaxed);
        if activity.exceeds_request(*position, length) {
            return Err(TransferError::RangeUnavailable);
        }
        let mut pieces = (0..chunk.len())
            .step_by(BUFFER_BYTES)
            .map(|start| chunk.slice(start..(start + BUFFER_BYTES).min(chunk.len())));
        while let Some((bytes, length)) = pieces.next().and_then(|bytes| {
            let length = activity.reserve(*position, bytes.len())?;
            Some((bytes, length))
        }) {
            self.resources.bandwidth.acquire(length).await;
            stage
                .write(
                    *position,
                    bytes.slice(..length),
                    buffer.clone(),
                    activity.written.clone(),
                )
                .await?;
            *position += length as u64;
            self.attempts.progress(length as u64);
        }
        Ok(())
    }
}

impl super::TransferResources {
    pub(crate) async fn read_tail(
        &self,
        body: &mut impl DownloadBody,
        len: usize,
    ) -> Result<Option<(Bytes, Lease)>, TransferError> {
        let Some(lease) = self.buffers.try_lease() else {
            return Ok(None);
        };
        let mut bytes = Vec::with_capacity(len);
        while let Some(chunk) = body.next_chunk().await.map_err(TransferError::Body)? {
            self.bytes_received
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
            (chunk.len() <= len - bytes.len())
                .then_some(())
                .ok_or(TransferError::RangeUnavailable)?;
            self.bandwidth.acquire(chunk.len()).await;
            bytes.extend_from_slice(&chunk);
        }
        if bytes.len() != len {
            return Err(TransferError::RangeUnavailable);
        }
        Ok(Some((bytes.into(), lease)))
    }
}
