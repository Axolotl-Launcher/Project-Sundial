// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{cmp::Reverse, path::Path, time::Duration};

use axlauncher_download_spi::{DEFAULT_CONCURRENCY, DownloadFailure, DownloadJob, FileDownloader};
use axlauncher_modpack::Download;
use axlauncher_worker::Cancellation;
use futures::{StreamExt, stream};

use super::{
    ManualFilePrompt, ModpackPackState, StageKind, StagedPack, offer_manual,
    offer_manual_after_failure,
};

const FIRST_RETRY: Duration = Duration::from_secs(2);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);
const RETRY_CONCURRENCY: usize = 4;
const MAX_STALLED_RETRY_ROUNDS: usize = 30;
const CANCELLED: &str = "Modpack installation cancelled.";

struct Batch<'a> {
    directory: &'a Path,
    files: &'a [Download],
    pending: Vec<usize>,
    limit: usize,
    failure: Option<String>,
    manual: &'a mut Vec<ManualFilePrompt>,
    remaining: &'a mut Vec<usize>,
    processed: usize,
    done_bytes: u64,
}

impl StagedPack {
    pub(in crate::desktop::modpacks) async fn download_remaining(
        &mut self,
        downloader: &impl FileDownloader,
        concurrency: usize,
        cancellation: &Cancellation,
        report: &impl Fn(ModpackPackState),
    ) -> Result<(), String> {
        tokio::select! {
            biased;
            () = cancellation.cancelled() => Err(CANCELLED.into()),
            result = self.download_batch(downloader, concurrency, report) => result,
        }
    }

    async fn download_batch(
        &mut self,
        downloader: &impl FileDownloader,
        concurrency: usize,
        report: &impl Fn(ModpackPackState),
    ) -> Result<(), String> {
        let mut batch = Batch {
            directory: self.staging.directory(),
            files: self.plan.downloads(),
            pending: std::mem::take(&mut self.remaining),
            limit: std::num::NonZeroUsize::new(concurrency)
                .map_or(DEFAULT_CONCURRENCY, std::num::NonZeroUsize::get),
            failure: None,
            manual: &mut self.manual,
            remaining: &mut self.remaining,
            processed: 0,
            done_bytes: 0,
        };
        let total = batch.pending.len();
        let total_bytes = batch.pending_bytes();
        let progress = |processed, done_bytes| {
            report(ModpackPackState::Downloading {
                processed,
                total,
                done_bytes,
                total_bytes,
            });
        };
        progress(0, 0);
        batch.download_pass(downloader, &progress).await?;
        if let Some(result) = batch.take_failure() {
            return result;
        }
        batch.limit = batch.limit.min(RETRY_CONCURRENCY);
        let mut delay = FIRST_RETRY;
        let mut stalled_rounds = 0;
        while !batch.pending.is_empty() && stalled_rounds < MAX_STALLED_RETRY_ROUNDS {
            let pending = batch.pending.len();
            self.stages
                .stage(StageKind::PackFiles)
                .requeue_failed(pending, batch.pending_bytes());
            tracing::info!(
                files = pending,
                delay_seconds = delay.as_secs(),
                "Retrying temporarily unavailable modpack files"
            );
            tokio::time::sleep(delay).await;
            batch.download_pass(downloader, &progress).await?;
            batch.failure_or_continue()?;
            (delay, stalled_rounds) = batch.next_retry(pending, delay, stalled_rounds);
        }
        batch.exhaust_stalled(&progress);
        batch.failure.map_or(Ok(()), Err)
    }
}

impl Batch<'_> {
    async fn download_pass(
        &mut self,
        downloader: &impl FileDownloader,
        progress: &impl Fn(usize, u64),
    ) -> Result<(), String> {
        let files = self.files;
        let directory = self.directory;
        let mut pending = std::mem::take(&mut self.pending);
        pending.sort_by_key(|&index| Reverse(files[index].size_hint().unwrap_or(0)));
        let mut jobs = stream::iter(pending)
            .map(|index| async move {
                let result = acquire(downloader, directory, &files[index]).await;
                (index, result)
            })
            .buffer_unordered(self.limit);
        while let Some((index, result)) = jobs.next().await {
            self.record(index, result, progress)?;
        }
        Ok(())
    }

    fn record(
        &mut self,
        index: usize,
        result: Transfer,
        progress: &impl Fn(usize, u64),
    ) -> Result<(), String> {
        match result {
            Transfer::Cancelled => return Err(CANCELLED.into()),
            Transfer::Retry => {
                self.pending.push(index);
                return Ok(());
            }
            Transfer::Downloaded => {}
            Transfer::Manual(file) => self.manual.push(file),
            Transfer::FailedManual(file, error) => {
                self.manual.push(file);
                self.failure.get_or_insert(error);
            }
            Transfer::Failed(error) => {
                self.remaining.push(index);
                self.failure.get_or_insert(error);
            }
        }
        self.processed += 1;
        self.done_bytes = self
            .done_bytes
            .saturating_add(self.files[index].size_hint().unwrap_or(0));
        progress(self.processed, self.done_bytes);
        Ok(())
    }

    fn failure_or_continue(&mut self) -> Result<(), String> {
        self.take_failure().unwrap_or(Ok(()))
    }

    fn take_failure(&mut self) -> Option<Result<(), String>> {
        let failure = self.failure.take()?;
        self.remaining.append(&mut self.pending);
        Some(Err(failure))
    }

    fn next_retry(&self, pending: usize, delay: Duration, stalled: usize) -> (Duration, usize) {
        if self.pending.len() < pending {
            (FIRST_RETRY, 0)
        } else {
            ((delay * 2).min(MAX_RETRY_DELAY), stalled + 1)
        }
    }

    fn exhaust_stalled(&mut self, progress: &impl Fn(usize, u64)) {
        for index in std::mem::take(&mut self.pending) {
            let error = format!(
                "{}: still unavailable after {MAX_STALLED_RETRY_ROUNDS} retry rounds without progress",
                self.files[index].path()
            );
            match offer_manual_after_failure(&self.files[index], error.clone()) {
                Some(file) => self.manual.push(file),
                None => self.remaining.push(index),
            }
            self.failure.get_or_insert(error);
            self.processed += 1;
            self.done_bytes = self
                .done_bytes
                .saturating_add(self.files[index].size_hint().unwrap_or(0));
            progress(self.processed, self.done_bytes);
        }
    }

    fn pending_bytes(&self) -> u64 {
        self.pending
            .iter()
            .filter_map(|&index| self.files[index].size_hint())
            .fold(0, u64::saturating_add)
    }
}

enum Transfer {
    Downloaded,
    Retry,
    Manual(ManualFilePrompt),
    FailedManual(ManualFilePrompt, String),
    Failed(String),
    Cancelled,
}

async fn acquire(downloader: &impl FileDownloader, directory: &Path, file: &Download) -> Transfer {
    if file.urls().is_empty() {
        return offer_manual(file).map_or_else(Transfer::Failed, Transfer::Manual);
    }
    match download(downloader, &directory.join(file.path()), file).await {
        Ok(()) => Transfer::Downloaded,
        Err(DownloadFailure::Cancelled) => Transfer::Cancelled,
        Err(DownloadFailure::Unavailable(_)) => Transfer::Retry,
        Err(error) => {
            let error = format!("{}: {error}", file.path());
            match offer_manual_after_failure(file, error.clone()) {
                Some(prompt) => Transfer::FailedManual(prompt, error),
                None => Transfer::Failed(error),
            }
        }
    }
}

async fn download(
    downloader: &impl FileDownloader,
    destination: &Path,
    file: &Download,
) -> Result<(), DownloadFailure> {
    let sources: Vec<_> = file.urls().iter().map(String::as_str).collect();
    let job = DownloadJob {
        sources: &sources,
        destination,
        sha1: file.sha1(),
        sha1_alternatives: &[],
        size: file.size_hint(),
        purpose: axlauncher_download_spi::DownloadPurpose::PackFile,
    };
    downloader.download(job, file.extra_digest()).await
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/core/src/desktop/modpacks/acquisition/transfer.rs"]
mod mode_tests;
