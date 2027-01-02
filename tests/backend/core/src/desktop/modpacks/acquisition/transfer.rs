// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;

use axlauncher_download_spi::{DownloadPurpose, ExtraDigest};
use axlauncher_storage::DataDir;

use super::super::tests::{fixture, test_owner};
use super::*;

struct ModpackLane;

impl FileDownloader for ModpackLane {
    async fn download(
        &self,
        job: DownloadJob<'_>,
        _: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        assert_eq!(job.purpose, DownloadPurpose::PackFile);
        Ok(())
    }
}

#[test]
fn modpack_payloads_request_the_modpack_admission_lane() {
    let root = tempfile::tempdir().unwrap();
    let plan = fixture(root.path(), &[("fixture.jar", 3)]);
    let file = &plan.downloads()[0];

    futures::executor::block_on(download(&ModpackLane, root.path(), file)).unwrap();
}

#[derive(Default)]
struct Intermittent(RefCell<Vec<String>>);

impl FileDownloader for Intermittent {
    async fn download(
        &self,
        job: DownloadJob<'_>,
        _: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        let name = job.destination.file_name().unwrap().to_str().unwrap();
        let mut calls = self.0.borrow_mut();
        let first = !calls.iter().any(|file| file == name);
        calls.push(name.into());
        match name {
            "retry.jar" if first => Err(DownloadFailure::Unavailable("timeout".into())),
            "missing.jar" => Err(DownloadFailure::NotFound("HTTP 404".into())),
            "disk.jar" => Err(DownloadFailure::Other("disk full".into())),
            _ => Ok(()),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn only_unavailable_files_retry_after_the_batch_and_count_once() {
    let root = tempfile::tempdir().unwrap();
    let files = [
        ("retry.jar", 8),
        ("missing.jar", 4),
        ("disk.jar", 2),
        ("ok.jar", 1),
    ];
    let data = DataDir::isolated(root.path()).unwrap();
    let owner = test_owner();
    let mut pack =
        StagedPack::new(fixture(root.path(), &files), &data, None, owner.stages()).unwrap();
    let server = Intermittent::default();
    let updates = RefCell::new(Vec::new());
    let result = pack
        .download_remaining(&server, 1, &Cancellation::default(), &|state| {
            updates.borrow_mut().push(state)
        })
        .await;
    assert!(result.unwrap_err().contains("missing.jar"));
    assert_eq!(
        server.0.into_inner(),
        [
            "retry.jar",
            "missing.jar",
            "disk.jar",
            "ok.jar",
            "retry.jar"
        ]
    );
    assert_eq!(
        updates.into_inner(),
        [(0, 0), (1, 4), (2, 6), (3, 7), (4, 15)].map(|(processed, done_bytes)| {
            ModpackPackState::Downloading {
                processed,
                done_bytes,
                total: 4,
                total_bytes: 15,
            }
        })
    );
    assert_eq!(pack.remaining.len(), 2);
    assert!(pack.manual_files().is_empty());
}

#[derive(Default)]
struct Recovering(RefCell<Vec<String>>);

impl FileDownloader for Recovering {
    async fn download(
        &self,
        job: DownloadJob<'_>,
        _: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        let name = job.destination.file_name().unwrap().to_str().unwrap();
        let mut calls = self.0.borrow_mut();
        calls.push(name.into());
        let finish_at = match name {
            "slow.jar" => 4,
            "quicker.jar" => 3,
            _ => 1,
        };
        if calls.iter().filter(|s| s.as_str() == name).count() < finish_at {
            return Err(DownloadFailure::Unavailable("temporary outage".into()));
        }
        Ok(())
    }
}

#[tokio::test(start_paused = true)]
async fn recovery_requeues_only_pending_files_and_resets_backoff_after_progress() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let files = [("slow.jar", 8), ("quicker.jar", 4), ("done.jar", 2)];
    let owner = test_owner();
    let mut pack =
        StagedPack::new(fixture(root.path(), &files), &data, None, owner.stages()).unwrap();
    let server = Recovering::default();
    let start = tokio::time::Instant::now();
    let updates = RefCell::new(Vec::new());
    pack.download_remaining(&server, 1, &Cancellation::default(), &|state| {
        updates.borrow_mut().push(state)
    })
    .await
    .unwrap();
    assert_eq!(start.elapsed(), Duration::from_secs(2 + 4 + 2));
    assert_eq!(
        server.0.into_inner(),
        [
            "slow.jar",
            "quicker.jar",
            "done.jar",
            "slow.jar",
            "quicker.jar",
            "slow.jar",
            "quicker.jar",
            "slow.jar"
        ]
    );
    assert_eq!(
        updates.into_inner(),
        [(0, 0), (1, 2), (2, 6), (3, 14)].map(|(processed, done_bytes)| {
            ModpackPackState::Downloading {
                processed,
                done_bytes,
                total: 3,
                total_bytes: 14,
            }
        })
    );
    assert!(pack.remaining.is_empty());
    assert!(pack.manual_files().is_empty());
}

#[tokio::test]
async fn cancellation_during_the_retry_delay_stops_the_next_request() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let plan = fixture(root.path(), &[("retry.jar", 3)]);
    let owner = test_owner();
    let mut pack = StagedPack::new(plan, &data, None, owner.stages()).unwrap();
    let server = Intermittent::default();
    let cancellation = Cancellation::default();
    let mut work = std::pin::pin!(pack.download_remaining(&server, 1, &cancellation, &|_| {}));
    assert!(futures::poll!(&mut work).is_pending());
    assert_eq!(*server.0.borrow(), ["retry.jar"]);
    cancellation.cancel();
    assert!(matches!(
        futures::poll!(work),
        std::task::Poll::Ready(Err(_))
    ));
    assert_eq!(*server.0.borrow(), ["retry.jar"]);
}
