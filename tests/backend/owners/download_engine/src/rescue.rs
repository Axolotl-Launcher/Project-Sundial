// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    DownloadEngine,
    retry_tests::{PRIMARY, Script, job, paused, whole},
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
