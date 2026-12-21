// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{cmp::Reverse, path::Path, time::Duration};

use axlauncher_download_spi::{DEFAULT_CONCURRENCY, DownloadFailure, DownloadJob, FileDownloader};
use axlauncher_modpack::Download;
use axlauncher_worker::Cancellation;
use futures::{StreamExt, stream};

use super::{ManualFilePrompt, ModpackPackState, StageKind, StagedPack, offer_manual};

const RETRY_DELAY: Duration = Duration::from_secs(2);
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
        batch
            .download_pass(downloader, Pass::Initial, &progress)
            .await?;
        if !batch.pending.is_empty() {
            self.stages
                .stage(StageKind::PackFiles)
                .requeue_failed(batch.pending.len(), batch.pending_bytes());
            tracing::info!(
                files = batch.pending.len(),
                "Retrying temporarily unavailable modpack files"
            );
            tokio::time::sleep(RETRY_DELAY).await;
            batch
                .download_pass(downloader, Pass::Retry, &progress)
                .await?;
        }
        batch.failure.map_or(Ok(()), Err)
    }
}

impl Batch<'_> {
    async fn download_pass(
        &mut self,
        downloader: &impl FileDownloader,
        pass: Pass,
        progress: &impl Fn(usize, u64),
    ) -> Result<(), String> {
        let files = self.files;
        let directory = self.directory;
        let mut pending = std::mem::take(&mut self.pending);
        pending.sort_by_key(|&index| Reverse(files[index].size_hint().unwrap_or(0)));
        let mut jobs = stream::iter(pending)
            .map(|index| async move {
                let result = acquire(downloader, directory, &files[index], pass).await;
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

    fn pending_bytes(&self) -> u64 {
        self.pending
            .iter()
            .filter_map(|&index| self.files[index].size_hint())
            .fold(0, u64::saturating_add)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Initial,
    Retry,
}

enum Transfer {
    Downloaded,
    Retry,
    Manual(ManualFilePrompt),
    Failed(String),
    Cancelled,
}

async fn acquire(
    downloader: &impl FileDownloader,
    directory: &Path,
    file: &Download,
    pass: Pass,
) -> Transfer {
    let manual =
        |reason| offer_manual(file, reason).map_or_else(Transfer::Failed, Transfer::Manual);
    if file.urls().is_empty() {
        return manual(None);
    }
    match download(downloader, &directory.join(file.path()), file).await {
        Ok(()) => Transfer::Downloaded,
        Err(DownloadFailure::Cancelled) => Transfer::Cancelled,
        Err(DownloadFailure::Unavailable(_)) if pass == Pass::Initial => Transfer::Retry,
        Err(error) => manual(Some(error.to_string())),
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
