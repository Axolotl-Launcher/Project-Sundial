// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Connection, DownloadBody, FileTransfer, Network, Ordering, PROBE, RangeProgress, RangeSource,
    RangeValidator, Schedule, Stage, TransferError, TransferMode, WaitBudget,
};
use crate::DownloadJob;
use crate::{
    blocking::cleanup,
    profile::LARGE,
    resume::{self, Resume},
    stage::Staged,
    verify::{Verification, verify},
};
use axlauncher_download_spi::ExtraDigest;
use axlauncher_storage::{DataDir, PartialIdentity};
use std::io;

struct Identity {
    total: u64,
    key: PartialIdentity,
    validator: Option<RangeValidator>,
}

impl<'a, 'resources, Net: Network> FileTransfer<'a, 'resources, Net> {
    pub(crate) async fn persistent(
        &self,
        data: &DataDir,
        resume: &Resume,
        check: Option<&Verification>,
        mode: &mut TransferMode,
        wait: &mut WaitBudget,
    ) -> Result<Option<Staged>, TransferError> {
        let outcome = self.resume_file(data, resume, check, mode, wait).await;
        if matches!(outcome, Err(TransferError::RangeUnavailable)) {
            resume.discard().await?;
            self.written.store(0, Ordering::Relaxed);
            *mode = TransferMode::Whole;
            return Ok(None);
        }
        outcome
    }

    async fn resume_file(
        &self,
        data: &DataDir,
        resume: &Resume,
        check: Option<&Verification>,
        mode: &mut TransferMode,
        wait: &mut WaitBudget,
    ) -> Result<Option<Staged>, TransferError> {
        let Some(Identity {
            total,
            key,
            validator,
        }) = self.identity(check, mode).await?
        else {
            return Ok(None);
        };
        let job = self.transfer.plan.job;
        let bound = validator.as_ref().map(|_| self.transfer.source);
        let Some(saved) = resume.open(data, job, key, bound).await? else {
            return Ok(None);
        };
        let mut progress = RangeProgress {
            source: RangeSource { total, validator },
            work: Schedule::missing(total, &saved.done),
        };
        let resumed = total - progress.work.unwritten();
        self.written.store(resumed, Ordering::Relaxed);
        self.transfer.resources.record_resumed(saved.newly_reused);
        self.transfer.signal.ranged.store(true, Ordering::Relaxed);
        let mut reader = saved.file.try_clone()?;
        let stage = Stage::persistent(saved.file, self.written, resume.clone());
        let result = resume
            .checkpoint_during(async {
                Ok(self.receive_persistent(&stage, &mut progress, wait).await)
            })
            .await?;
        stage.drain().await;
        drop(stage);
        resume.flush().await?;
        if let Some(connection) = result? {
            drop(reader);
            resume.discard().await?;
            return self.whole_fallback(connection, check, mode).await.map(Some);
        }
        let verification = verify(&mut reader, job, check).await;
        drop(reader);
        let file = resume.take()?;
        match verification {
            Err(error @ TransferError::IntegrityMismatch(_)) => {
                cleanup(move || file.discard()).await?;
                return Err(resume_error(error, resumed));
            }
            other => other?,
        }
        Ok(Some(Staged::Partial(Box::new(file))))
    }

    async fn receive_persistent(
        &self,
        stage: &Stage,
        progress: &mut RangeProgress,
        wait: &mut WaitBudget,
    ) -> Result<Option<Connection<'a, impl DownloadBody + use<'a, 'resources, Net>>>, TransferError>
    {
        let total = progress.source.total;
        if progress.work.untouched(total) && self.parallel_start(total) {
            return self.open_ranges(stage, progress, wait, false).await;
        }
        self.continue_ranges(stage, progress, wait).await?;
        Ok(None)
    }

    async fn whole_fallback(
        &self,
        connection: Connection<'_, impl DownloadBody>,
        check: Option<&Verification>,
        mode: &mut TransferMode,
    ) -> Result<Staged, TransferError> {
        let job = self.transfer.plan.job;
        let primary = async {
            let mut file = Stage::create(job.destination).await?;
            let stage = Stage::new(&mut file, self.written)?;
            self.ignored_range(connection, &stage, mode).await?;
            drop(stage);
            verify(file.file(), job, check).await?;
            Ok(file)
        };
        self.transfer
            .compete(Box::pin(primary), check, self.written)
            .await
            .map(Staged::Temp)
    }

    async fn identity(
        &self,
        check: Option<&Verification>,
        mode: &mut TransferMode,
    ) -> Result<Option<Identity>, TransferError> {
        let job = self.transfer.plan.job;
        if job.size.is_some_and(|total| total < LARGE)
            || job.size.is_none() && (!self.profile.probe_unknown || self.profile.parallelism <= 1)
        {
            return Ok(None);
        }
        if let Some(total) = job.size
            && self.transfer.plan.trusted
        {
            return Ok(digest(job, total, check)?.map(|key| Identity {
                total,
                key,
                validator: None,
            }));
        }
        let connection = self
            .transfer
            .open_for_range(PROBE, None, self.transfer.attempts.is_recovery(), None)
            .await?;
        let Some(range) = connection.response.range.filter(|r| r.interval == PROBE) else {
            return Err(TransferError::RangeUnavailable);
        };
        let total = job.size.unwrap_or(range.total);
        *mode = TransferMode::Probed(total);
        if total < LARGE {
            return Ok(None);
        }
        if self.transfer.plan.trusted {
            return Ok(digest(job, total, check)?.map(|key| Identity {
                total,
                key,
                validator: None,
            }));
        }
        let mut validator = RangeValidator::from_response(&connection.response, false)
            .ok_or(TransferError::RangeUnavailable)?;
        let key = validator
            .resumable_identity(total)
            .map_err(|_| TransferError::RangeUnavailable)?;
        Ok(Some(Identity {
            total,
            key,
            validator: Some(validator),
        }))
    }
}

fn resume_error(error: TransferError, resumed: u64) -> TransferError {
    if resumed == 0 {
        error
    } else {
        TransferError::InvalidResume
    }
}
fn digest(
    job: DownloadJob<'_>,
    size: u64,
    check: Option<&Verification>,
) -> io::Result<Option<PartialIdentity>> {
    if size < LARGE {
        return Ok(None);
    }
    if let Some(Verification::Digest(ExtraDigest::Sha512(a, b))) = check {
        use std::fmt::Write;
        let mut hash = String::with_capacity(128);
        for byte in a.iter().chain(b) {
            write!(hash, "{byte:02x}").map_err(io::Error::other)?;
        }
        return PartialIdentity::digest(size, "sha512", &hash).map(Some);
    }
    match job
        .sha1
        .or_else(|| job.sha1_alternatives.first().map(String::as_str))
    {
        Some(value) => resume::identity(size, value),
        None => Ok(None),
    }
}
