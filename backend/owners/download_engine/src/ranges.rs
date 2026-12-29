// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use axlauncher_network_spi::{ByteRange, DownloadBody, Network};
use axlauncher_storage::AtomicFile;

use crate::profile::Profile;
use crate::retry::WaitBudget;
use crate::stage::Stage;
use crate::transfer::{Connection, RangeValidator, Transfer, TransferError};

mod download;
mod peers;
mod persistent;
pub(crate) mod ramp;
mod schedule;
pub(crate) mod segments;
pub(crate) mod startup;

use schedule::Schedule;

pub(crate) const RANGE_THRESHOLD: u64 = 1024 * 1024 + 1;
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

impl<'a, 'resources, Net: Network> FileTransfer<'a, 'resources, Net> {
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
        if let Some(total) = size.filter(|&total| total >= RANGE_THRESHOLD) {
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

    fn parallel_start(&self, total: u64) -> bool {
        self.profile.parallel_start
            && self.profile.parallelism > 1
            && self.transfer.plan.job.size == Some(total)
            && !self.transfer.attempts.is_recovery()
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
            return self.ignored_range(connection, stage, mode).await;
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
        let mut progress = RangeProgress {
            source: RangeSource {
                total,
                validator: None,
            },
            work: Schedule::missing(total, &[]),
        };
        let result = self.open_ranges(stage, &mut progress, wait, recovery).await;
        if result.as_ref().is_err_and(TransferError::origin_throttle)
            && !progress.work.untouched(total)
        {
            *mode = TransferMode::Paused(Box::new(progress));
        }
        if let Some(connection) = result? {
            self.ignored_range(connection, stage, mode).await?;
        }
        Ok(())
    }

    fn initial_ranges(&self, total: u64) -> Schedule {
        let transfer = self.transfer;
        let tail = transfer.range_endgame();
        let minimum = segments::minimum(self.profile.min_split, tail);
        let count = (total / minimum).clamp(1, self.profile.parallelism as u64) as usize;
        let budget = transfer.plan.budget;
        if budget.unsplit() {
            return startup::opening(&self.profile, total, count);
        }
        // Only the first source owns the extra split credits. On a
        // new source, keep two ordinary requests for recovery.
        let slots = budget.split_slots(transfer.source).max(1);
        Schedule::stripes(total, count.min(slots))
    }

    async fn open_ranges(
        &self,
        stage: &Stage,
        progress: &mut RangeProgress,
        wait: &mut WaitBudget,
        recovery: bool,
    ) -> Result<Option<Connection<'a, impl DownloadBody + use<'a, 'resources, Net>>>, TransferError>
    {
        let transfer = self.transfer;
        let total = progress.source.total;
        if let Some(share) = transfer.share {
            share.set_remaining(Some(total));
        }
        let parallel = self.parallel_start(total);
        let mut work = if parallel {
            // Confirm range support with the first stripe. Even an origin
            // advertising Accept-Ranges can return a whole response.
            transfer.signal.ranged.store(true, Ordering::Relaxed);
            self.initial_ranges(total)
        } else {
            Schedule::default()
        };
        let interval = work.next().map_or(
            ByteRange {
                start: 0,
                end: total,
            },
            |item| item.interval(),
        );
        let connection = transfer
            .open_first_range(interval, recovery, parallel)
            .await?;
        let Some(range) = connection.response.range else {
            // A full body needs unbounded temporary storage. Hand it back
            // before the first write can enter a fixed-size resume journal.
            return Ok(Some(connection));
        };
        let validator = if parallel {
            None
        } else {
            RangeValidator::from_response(&connection.response, transfer.plan.trusted)
        };
        let probed_length_changed = transfer.plan.job.size.is_none() && range.total != total;
        if range.interval != interval
            || (!transfer.plan.trusted && (validator.is_none() || probed_length_changed))
        {
            return Err(TransferError::RangeUnavailable);
        }
        transfer.signal.ranged.store(true, Ordering::Relaxed);
        progress.source.validator = validator;
        progress.work = work;
        download::download(
            transfer,
            &self.profile,
            stage,
            progress,
            Some((interval, connection)),
            wait,
        )
        .await?;
        Ok(None)
    }

    async fn ignored_range(
        &self,
        connection: Connection<'_, impl DownloadBody>,
        stage: &Stage,
        mode: &mut TransferMode,
    ) -> Result<(), TransferError> {
        self.transfer.signal.ranged.store(false, Ordering::Relaxed);
        self.transfer.network.observe_download(
            self.transfer.source,
            axlauncher_network_spi::DownloadObservation::RangeUnsupported,
        );
        *mode = TransferMode::Whole;
        self.transfer.whole(connection, stage).await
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

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/ranges/pressure.rs"]
mod pressure;
