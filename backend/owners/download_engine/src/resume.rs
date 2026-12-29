// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Identity and checkpoint policy for persistent download staging.

use std::io;
use std::time::{Duration, Instant};

use axlauncher_storage::{PartialIdentity, ResumableStage};

use crate::{DownloadJob, blocking::blocking, profile::LARGE};

use axlauncher_storage::DataDir;
use std::fs::File;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
pub(crate) const CHECKPOINT_BYTES: u64 = 4 * 1024 * 1024;
pub(crate) const CHECKPOINT_TIME: Duration = Duration::from_secs(2);

pub(crate) fn identity(size: u64, sha1: &str) -> io::Result<Option<PartialIdentity>> {
    if size < LARGE {
        return Ok(None);
    }
    if sha1.len() != 40 || !sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(None);
    }
    PartialIdentity::digest(size, "sha1", sha1).map(Some)
}

pub(crate) struct Checkpoint {
    last_bytes: u64,
    last_at: Instant,
}

impl Checkpoint {
    pub(crate) fn new(stage: &ResumableStage) -> Self {
        Self {
            last_bytes: stage
                .intervals()
                .iter()
                .map(|[start, end]| end - start)
                .sum(),
            last_at: Instant::now(),
        }
    }

    pub(crate) fn due(&mut self, written: u64) -> bool {
        if written.saturating_sub(self.last_bytes) < CHECKPOINT_BYTES
            && self.last_at.elapsed() < CHECKPOINT_TIME
        {
            return false;
        }
        self.last_bytes = written;
        self.last_at = Instant::now();
        true
    }
}

// A file job keeps the lock even when cancellation drops the range futures.
#[derive(Default, Clone)]
pub(crate) struct Resume(Arc<Mutex<Option<Journal>>>);
struct Journal {
    stage: ResumableStage,
    id: PartialIdentity,
    source: Option<String>,
    done: Vec<[u64; 2]>,
    checkpoint: Checkpoint,
    counted: u64,
}

pub(crate) struct Recovered {
    pub file: File,
    pub done: Vec<[u64; 2]>,
    pub newly_reused: u64,
}
impl Resume {
    fn lock(&self) -> MutexGuard<'_, Option<Journal>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub(crate) async fn open(
        &self,
        data: &DataDir,
        job: DownloadJob<'_>,
        id: PartialIdentity,
        source: Option<&str>,
    ) -> io::Result<Option<Recovered>> {
        let (data, path, source) = (
            data.clone(),
            job.destination.to_owned(),
            source.map(str::to_owned),
        );
        let resume = self.clone();
        blocking(move || resume.open_file(&data, &path, id, source)).await
    }
    fn open_file(
        &self,
        data: &DataDir,
        path: &std::path::Path,
        id: PartialIdentity,
        source: Option<String>,
    ) -> io::Result<Option<Recovered>> {
        let mut slot = self.lock();
        if slot
            .as_ref()
            .is_some_and(|j| j.id != id || j.source != source)
            && let Some(old) = slot.take()
        {
            old.stage.discard()?;
        }
        if slot.is_none() {
            *slot = ResumableStage::open(data, path, id.clone())?.map(|stage| Journal {
                checkpoint: Checkpoint::new(&stage),
                done: stage.intervals().to_vec(),
                id,
                source,
                stage,
                counted: 0,
            });
        }
        let Some(journal) = slot.as_mut() else {
            return Ok(None);
        };
        let bytes = journal.bytes();
        let newly_reused = bytes.saturating_sub(journal.counted);
        journal.counted = bytes;
        Ok(Some(Recovered {
            file: journal.stage.try_clone_file()?,
            done: journal.done.clone(),
            newly_reused,
        }))
    }
    pub(crate) fn record(&self, start: u64, end: u64) -> io::Result<()> {
        let mut slot = self.lock();
        let j = slot.as_mut().ok_or_else(missing)?;
        let done = &mut j.done;
        let first = done.partition_point(|v| v[1] < start);
        let last = done.partition_point(|v| v[0] <= end);
        let mut merged = [start, end];
        if first < last {
            merged[0] = start.min(done[first][0]);
            merged[1] = end.max(done[last - 1][1]);
        }
        done.splice(first..last, [merged]);
        if j.checkpoint.due(j.bytes()) {
            j.flush()?;
        }
        Ok(())
    }
    pub(crate) async fn flush(&self) -> io::Result<()> {
        if self.0.try_lock().is_ok_and(|slot| slot.is_none()) {
            return Ok(());
        }
        let resume = self.clone();
        blocking(move || {
            resume.lock().as_mut().map(Journal::flush).transpose()?;
            Ok(())
        })
        .await
    }
    pub(crate) fn take(&self) -> io::Result<ResumableStage> {
        self.lock().take().map(|j| j.stage).ok_or_else(missing)
    }
    pub(crate) async fn discard(&self) -> io::Result<()> {
        let resume = self.clone();
        blocking(move || {
            resume
                .lock()
                .take()
                .map(|j| j.stage.discard())
                .transpose()?;
            Ok(())
        })
        .await
    }
    pub(crate) async fn checkpoint_during<T>(
        &self,
        work: impl Future<Output = io::Result<T>>,
    ) -> io::Result<T> {
        if tokio::runtime::Handle::try_current().is_err() {
            return work.await;
        }
        let mut work = std::pin::pin!(work);
        loop {
            tokio::select! {
                biased;
                result = &mut work => return result,
                () = tokio::time::sleep(CHECKPOINT_TIME) => {}
            }
            // The scoped disk mutex is FIFO. A writer ahead of this
            // checkpoint needs its future polled to accept the permit.
            let mut flush = std::pin::pin!(self.flush());
            tokio::select! {
                biased;
                result = &mut flush => result?,
                result = &mut work => {
                    flush.await?;
                    return result;
                }
            }
        }
    }
}
fn missing() -> io::Error {
    io::Error::other("missing partial download journal")
}
impl Journal {
    fn bytes(&self) -> u64 {
        self.done.iter().map(|[a, b]| b - a).sum()
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.stage.intervals() != self.done {
            self.stage.record(&self.done)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/resume.rs"]
mod tests;
