// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    DownloadEngine,
    retry_tests::{ALTERNATE, PRIMARY, Script, job, paused, whole},
};
use axlauncher_download_spi::DownloadFailure;
use axlauncher_network_spi::{FetchError, RangeRequest};
use std::cell::Cell;
#[test]
fn parking_stops_at_lane_drain_or_ten_seconds() {
    paused(async {
        let lane = LaneFiles::default();
        let other = lane.enter();
        let start = tokio::time::Instant::now();
        lane.park().await;
        assert_eq!(start.elapsed(), Duration::from_secs(10));
        tokio::join!(lane.park(), async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            drop(other);
        });
        assert_eq!(start.elapsed(), Duration::from_secs(11));
    });
}
#[test]
fn transient_exhaustion_gets_one_fresh_round() {
    paused(async {
        exhaust(true).await;
        exhaust(false).await;
    });
}
async fn exhaust(recover: bool) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("object");
    let count = Cell::new(0);
    let net = Script(|_: &str, _: Option<RangeRequest<'_>>| {
        count.set(count.get() + 1);
        if recover && count.get() == 5 {
            return Ok(whole(b"ok".as_slice(), false));
        }
        Err(FetchError::Retryable("unavailable".into()))
    });
    let result = DownloadEngine::default()
        .download_cancellable(
            &net,
            job(&dest, &[PRIMARY], 2),
            None,
            std::future::pending(),
            || true,
            &std::sync::Arc::default(),
        )
        .await;
    assert_eq!(dest.exists(), recover);
    assert_eq!(count.get(), if recover { 5 } else { 8 });
    assert!(
        matches!(result,Ok(()) if recover)
            || matches!(result,Err(DownloadFailure::Unavailable(_)) if !recover)
    );
}
#[test]
fn pack_rescue_retries_the_interrupted_cdn_even_when_another_replica_rejected_the_file() {
    paused(async {
        for status in [403, 404] {
            rescue_replica(status).await;
        }
    });
}

async fn rescue_replica(status: u16) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("file.jar");
    let refusals = Cell::new(0);
    let attempts = Cell::new(0);
    let net = Script(|url: &str, _: Option<RangeRequest<'_>>| {
        if url == PRIMARY {
            refusals.set(refusals.get() + 1);
            return Err(FetchError::Rejected {
                status,
                body: vec![],
            });
        }
        attempts.set(attempts.get() + 1);
        if attempts.get() < 5 {
            return Err(FetchError::Retryable("connection reset".into()));
        }
        Ok(whole(b"abc".as_slice(), false))
    });
    let mut request = job(&dest, &[PRIMARY, ALTERNATE], 3);
    request.purpose = axlauncher_download_spi::DownloadPurpose::PackFile;
    request.sha1 = Some("a9993e364706816aba3e25717850c26c9cd0d89d");
    DownloadEngine::default()
        .download(&net, request)
        .await
        .unwrap();
    assert_eq!(refusals.get(), 1);
    assert_eq!(attempts.get(), 5);
    assert_eq!(std::fs::read(dest).unwrap(), b"abc");
}

#[test]
fn permanent_pack_rejections_do_not_restart_a_download() {
    paused(async {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("file.jar");
        let attempts = Cell::new(0);
        let net = Script(|_: &str, _: Option<RangeRequest<'_>>| {
            attempts.set(attempts.get() + 1);
            Err(FetchError::Rejected {
                status: 404,
                body: Vec::new(),
            })
        });
        let mut request = job(&dest, &[PRIMARY, ALTERNATE], 3);
        request.purpose = axlauncher_download_spi::DownloadPurpose::PackFile;
        let result = DownloadEngine::default()
            .download_cancellable(
                &net,
                request,
                None,
                std::future::pending(),
                || true,
                &std::sync::Arc::default(),
            )
            .await;
        assert!(matches!(result, Err(DownloadFailure::NotFound(_))));
        assert_eq!(attempts.get(), 2);
    });
}

#[test]
fn progress_refreshes_recoveries_without_raising_the_request_ceiling() {
    let attempts = crate::retry::Attempts::default();
    let requests = crate::retry::Requests::default();
    for _ in 0..11 {
        assert!(requests.reserve(PRIMARY));
        assert!(attempts.dispatch_recovery());
        attempts.progress(1 << 20);
    }
    assert!(!requests.reserve(PRIMARY));
    requests.begin_rescue();
    attempts.reset();
    assert!(requests.reserve(PRIMARY));
    assert!(!requests.reserve(PRIMARY));
}

#[test]
fn a_progressing_file_can_use_the_twelfth_request_for_rescue() {
    paused(async {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("object");
        let count = Cell::new(0);
        let net = Script(|_: &str, _: Option<RangeRequest<'_>>| {
            count.set(count.get() + 1);
            Ok(whole(vec![42; 1 << 20], count.get() < 12))
        });
        DownloadEngine::default()
            .download(&net, job(&dest, &[PRIMARY], 1 << 20))
            .await
            .unwrap();
        assert_eq!(count.get(), 12);
        assert_eq!(std::fs::metadata(dest).unwrap().len(), 1 << 20);
    });
}
