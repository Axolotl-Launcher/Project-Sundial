// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{SegmentActivity, Transfer, TransferError};
use crate::{
    resources::{BUFFER_BYTES, Lease},
    stage::Stage,
};
use axlauncher_network_spi::{ByteRange, DownloadBody, FetchError, Network};
use bytes::Bytes;
use std::collections::VecDeque;
use std::sync::{Arc, atomic::Ordering};

// The first bytes may already be on disk by the time the replacement overtakes
// the original. Keep offsets so a pending write can settle before the handoff.
pub(crate) struct Ahead {
    interval: ByteRange,
    position: u64,
    chunks: VecDeque<(u64, Bytes, Lease)>,
}

impl Ahead {
    fn push(&mut self, chunk: Bytes, lease: Lease, activity: &SegmentActivity) -> Option<()> {
        let next = self.position.checked_add(chunk.len() as u64)?;
        let live = activity.remaining();
        let allowance = ((self.interval.end - self.interval.start) / 4).min(256 * 1024);
        if chunk.is_empty()
            || next > self.interval.end
            || live.end != self.interval.end
            || live.start >= live.end
            || live.start.checked_sub(self.interval.start)? > allowance
        {
            return None;
        }
        self.discard_written(activity.committed());
        self.chunks.push_back((self.position, chunk, lease));
        self.position = next;
        Some(())
    }

    fn discard_written(&mut self, committed: u64) {
        while self
            .chunks
            .front()
            .is_some_and(|(at, bytes, _)| *at + bytes.len() as u64 <= committed)
        {
            self.chunks.pop_front();
        }
    }

    fn next(&mut self, position: u64) -> Result<Option<(Bytes, Lease)>, TransferError> {
        self.discard_written(position);
        let Some((start, data, lease)) = self.chunks.pop_front() else {
            return Ok(None);
        };
        let skip = position
            .checked_sub(start)
            .ok_or(TransferError::RangeUnavailable)?;
        Ok(Some((data.slice(skip as usize..), lease)))
    }

    fn caught_up(&self, activity: &SegmentActivity) -> bool {
        let live = activity.remaining();
        self.position >= live.start.saturating_add(4096).min(live.end)
    }
}

impl<Net: Network> Transfer<'_, Net> {
    fn count_data(&self, length: u64) {
        self.signal.bytes.fetch_add(length, Ordering::Relaxed);
        self.resources
            .connections
            .observe(crate::connections::Sample::Bytes(length));
        self.resources
            .bytes_received
            .fetch_add(length, Ordering::Relaxed);
    }

    pub(crate) async fn read_ahead(
        &self,
        body: &mut impl DownloadBody,
        activity: &SegmentActivity,
        interval: ByteRange,
    ) -> Option<Ahead> {
        let mut ahead = Ahead {
            interval,
            position: interval.start,
            chunks: VecDeque::new(),
        };
        while !ahead.caught_up(activity) && ahead.chunks.len() < 8 && !self.resources.limited() {
            // Only use idle permits. Waiting for buffers could stall the primary.
            let lease = self.resources.buffers.try_lease()?;
            let chunk = body
                .next_chunk()
                .await
                .inspect_err(|e| self.transport_error(e))
                .ok()??;
            self.count_data(chunk.len() as u64);
            ahead.push(chunk, lease, activity)?;
        }
        (ahead.caught_up(activity) && !self.resources.limited()).then_some(ahead)
    }

    pub(crate) async fn finish_ahead(
        &self,
        body: &mut impl DownloadBody,
        stage: &Stage,
        activity: &SegmentActivity,
        mut ahead: Ahead,
    ) -> Result<(), TransferError> {
        let mut position = activity.committed();
        while !activity.reached(position)
            && let Some((data, lease)) = ahead.next(position)?
        {
            self.write_chunk(stage, &mut position, data, activity, Arc::new(lease))
                .await?;
        }
        self.copy_body(body, stage, activity, Some(position)).await
    }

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
            self.count_data(chunk.len() as u64);
            self.write_chunk(stage, &mut position, chunk, activity, Arc::new(buffer))
                .await?;
        }
        let measured = !self.resources.bandwidth.is_limited();
        let bytes = position - start;
        let active = started.elapsed();
        if measured && offset.is_some() && activity.ended(position).is_ok() {
            self.plan.budget.completed_segment(bytes, active);
        }
        if measured {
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
