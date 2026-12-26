// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use axlauncher_network_spi::{ByteRange, Network};
use axlauncher_storage::AtomicFile;

use crate::profile::Profile;
use crate::retry::WaitBudget;
use crate::stage::Stage;
use crate::transfer::{RangeValidator, Transfer, TransferError};

mod download;
mod peers;
mod persistent;
mod ramp;
mod schedule;
mod segments;

use schedule::Schedule;

const RANGE_THRESHOLD: u64 = 1024 * 1024 + 1;
const PROBE: ByteRange = ByteRange { start: 0, end: 1 };

#[derive(Default)]
pub(crate) enum TransferMode {
    #[default]
    Discover,
    Probed(u64),
    Ranged(u64),
    Paused(Box<RangeProgress>),
    Whole,
}

pub(crate) struct FileTransfer<'a, 'resources, Net> {
    pub(crate) transfer: &'a Transfer<'resources, Net>,
    pub(crate) profile: Profile,
    pub(crate) written: &'a Arc<AtomicU64>,
}

impl<Net: Network> FileTransfer<'_, '_, Net> {
    pub(crate) async fn run(
        &self,
        destination: &Path,
        size: Option<u64>,
        staging: &mut AtomicFile,
        mode: &mut TransferMode,
        wait: &mut WaitBudget,
    ) -> Result<(), TransferError> {
        let stage = Stage::new(staging, self.written)?;
        if matches!(mode, TransferMode::Whole) {
            return self
                .transfer
                .open_whole(&stage, self.transfer.attempts.is_recovery())
                .await;
        }
        let attempt = self.run_ranges(size, &stage, mode, wait).await;
        stage.drain().await;
        drop(stage);
        if !matches!(attempt, Err(TransferError::RangeUnavailable)) {
            return attempt;
        }
        *mode = TransferMode::Whole;
        self.written.store(0, Ordering::Relaxed);
        *staging = Stage::create(destination).await?;
        let stage = Stage::new(staging, self.written)?;
        self.transfer.open_whole(&stage, false).await
    }

    async fn run_ranges(
        &self,
        size: Option<u64>,
        stage: &Stage,
        mode: &mut TransferMode,
        wait: &mut WaitBudget,
    ) -> Result<(), TransferError> {
        if let TransferMode::Paused(progress) = mode {
            let total = progress.source.total;
            let result = self.continue_ranges(stage, progress, wait).await;
            return restore_mode(mode, total, result);
        }
        if let TransferMode::Probed(total) = *mode {
            return self.after_probe(stage, mode, wait, total).await;
        }
        if let TransferMode::Ranged(total) = *mode {
            return self
                .ranged(
                    stage,
                    total,
                    mode,
                    wait,
                    self.transfer.attempts.is_recovery(),
                )
                .await;
        }
        let known = size.filter(|&total| total >= RANGE_THRESHOLD);
        if let Some(total) = known.filter(|_| {
            self.profile.parallel_start
                && self.profile.parallelism > 1
                && !self.transfer.attempts.is_recovery()
        }) {
            *mode = TransferMode::Ranged(total);
            return self.parallel_start(stage, total, mode, wait).await;
        }
        if let Some(total) = known {
            *mode = TransferMode::Ranged(total);
            return self
                .ranged(
                    stage,
                    total,
                    mode,
                    wait,
                    self.transfer.attempts.is_recovery(),
                )
                .await;
        }
        if size.is_none() && self.profile.probe_unknown && self.profile.parallelism > 1 {
            return self.probe(stage, mode, wait).await;
        }
        *mode = TransferMode::Whole;
        self.transfer
            .open_whole(stage, self.transfer.attempts.is_recovery())
            .await
    }

    async fn parallel_start(
        &self,
        stage: &Stage,
        total: u64,
        mode: &mut TransferMode,
        wait: &mut WaitBudget,
    ) -> Result<(), TransferError> {
        let mut progress = RangeProgress {
            source: RangeSource {
                total,
                validator: None,
            },
            work: Schedule::missing(total, &[]),
        };
        self.transfer.signal.ranged.store(true, Ordering::Relaxed);
        let result = self.continue_ranges(stage, &mut progress, wait).await;
        if result.as_ref().is_err_and(TransferError::origin_throttle) {
            *mode = TransferMode::Paused(Box::new(progress));
        }
        result
    }

    async fn probe(
        &self,
        stage: &Stage,
        mode: &mut TransferMode,
        wait: &mut WaitBudget,
    ) -> Result<(), TransferError> {
        let connection = self
            .transfer
            .open_for_range(PROBE, None, self.transfer.attempts.is_recovery(), None)
            .await?;
        let Some(range) = connection.response.range else {
            self.transfer.network.observe_download(
                self.transfer.source,
                axlauncher_network_spi::DownloadObservation::RangeUnsupported,
            );
            *mode = TransferMode::Whole;
            return self.transfer.whole(connection, stage).await;
        };
        if range.interval != PROBE
            || (!self.transfer.plan.trusted
                && RangeValidator::from_response(&connection.response, false).is_none())
        {
            return Err(TransferError::RangeUnavailable);
        }
        drop(connection);
        self.after_probe(stage, mode, wait, range.total).await
    }

    async fn after_probe(
        &self,
        stage: &Stage,
        mode: &mut TransferMode,
        wait: &mut WaitBudget,
        total: u64,
    ) -> Result<(), TransferError> {
        if total < RANGE_THRESHOLD {
            *mode = TransferMode::Whole;
            return self.transfer.open_whole(stage, false).await;
        }
        *mode = TransferMode::Ranged(total);
        self.ranged(stage, total, mode, wait, false).await
    }

    async fn ranged(
        &self,
        stage: &Stage,
        total: u64,
        mode: &mut TransferMode,
        wait: &mut WaitBudget,
        recovery: bool,
    ) -> Result<(), TransferError> {
        if let Some(share) = self.transfer.share {
            share.set_remaining(Some(total));
        }
        let interval = ByteRange {
            start: 0,
            end: total,
        };
        let connection = self
            .transfer
            .open_for_range(interval, None, recovery, None)
            .await?;
        let Some(range) = connection.response.range else {
            self.transfer.network.observe_download(
                self.transfer.source,
                axlauncher_network_spi::DownloadObservation::RangeUnsupported,
            );
            *mode = TransferMode::Whole;
            return self.transfer.whole(connection, stage).await;
        };
        self.transfer.check_total(range.total, total)?;
        let validator =
            RangeValidator::from_response(&connection.response, self.transfer.plan.trusted);
        if range.interval != interval
            || range.total != total
            || (!self.transfer.plan.trusted && validator.is_none())
        {
            return Err(TransferError::RangeUnavailable);
        }
        self.transfer.signal.ranged.store(true, Ordering::Relaxed);
        let source = RangeSource { total, validator };
        let mut progress = RangeProgress {
            source,
            work: Schedule::default(),
        };
        let result = download::download(
            self.transfer,
            &self.profile,
            stage,
            &mut progress,
            Some((interval, connection)),
            wait,
        )
        .await;
        if result.as_ref().is_err_and(TransferError::origin_throttle) {
            *mode = TransferMode::Paused(Box::new(progress));
        }
        result
    }

    async fn continue_ranges(
        &self,
        stage: &Stage,
        progress: &mut RangeProgress,
        wait: &mut WaitBudget,
    ) -> Result<(), TransferError> {
        if let Some(share) = self.transfer.share {
            share.set_remaining(Some(progress.work.unwritten()));
        }
        download::download::<Net, Option<bytes::Bytes>>(
            self.transfer,
            &self.profile,
            stage,
            progress,
            None,
            wait,
        )
        .await
    }
}

struct RangeSource {
    total: u64,
    validator: Option<RangeValidator>,
}

pub(crate) struct RangeProgress {
    source: RangeSource,
    work: Schedule,
}

fn restore_mode(
    mode: &mut TransferMode,
    total: u64,
    result: Result<(), TransferError>,
) -> Result<(), TransferError> {
    if !result.as_ref().is_err_and(TransferError::origin_throttle) {
        *mode = TransferMode::Ranged(total);
    }
    result
}
