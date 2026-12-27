// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::DownloadEngine;
use crate::retry_tests::{PRIMARY, job, paused};
use axlauncher_network_spi::{
    DownloadBody, DownloadHost, DownloadProtocol, DownloadResponse, FetchError, HostKind, Network,
    RangeRequest, ResponseRange,
};
use bytes::Bytes;
use std::cell::{Cell, RefCell};
use std::num::NonZeroUsize;
use tokio::time::{Duration, Instant, sleep};

struct Origin {
    data: Bytes,
    limit: usize,
    retry_after: Option<Duration>,
    drain: Duration,
    active: Cell<usize>,
    recovered: Cell<usize>,
    resumed: RefCell<Vec<u64>>,
    rejected: Cell<Option<Instant>>,
    rejections: Cell<usize>,
}

struct Response<'a> {
    origin: &'a Origin,
    bytes: Bytes,
    hold: bool,
    stalled: bool,
}

impl Drop for Response<'_> {
    fn drop(&mut self) {
        self.origin.active.set(self.origin.active.get() - 1);
    }
}

impl DownloadBody for Response<'_> {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, FetchError> {
        if self.bytes.is_empty() {
            return Ok(None);
        }
        if self.hold {
            return std::future::pending().await;
        }
        // Stall the tail only after the shared origin has left its cooldown.
        if !self.stalled
            && let Some(at) = self.origin.rejected.get()
            && at.elapsed() >= Duration::from_secs(32)
        {
            self.stalled = true;
            sleep(Duration::from_secs(2)).await;
        }
        sleep(Duration::from_millis(200)).await;
        self.hold = self.origin.rejected.get().is_none();
        let size = if self.hold { 128 } else { 32 };
        let size = self.bytes.len().min(size * 1024);
        Ok(Some(self.bytes.split_to(size)))
    }
}

impl Network for Origin {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }

    fn download_host(&self, _: &str) -> DownloadHost {
        DownloadHost {
            kind: HostKind::ContentCdn,
            limit: NonZeroUsize::new(64).unwrap(),
        }
    }

    async fn open_download(
        &self,
        _: &str,
        _: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let interval = range.unwrap().interval;
        let active = self.active.get() + 1;
        if let Some(rejected) = self.rejected.get() {
            assert!(rejected.elapsed() >= self.retry_after.unwrap_or_default());
            self.recovered.set(self.recovered.get().max(active));
            self.resumed
                .borrow_mut()
                .push(interval.end - interval.start);
        }
        // Some origins keep charging old streams until they process the reset.
        let draining = self
            .rejected
            .get()
            .is_some_and(|at| at.elapsed() < self.drain);
        if active > self.limit || draining {
            // A zero-length 429 can beat the accepted response headers.
            sleep(Duration::from_millis(10)).await;
            self.rejections.set(self.rejections.get() + 1);
            self.rejected.set(Some(Instant::now()));
            return Err(FetchError::HttpRetryable {
                status: 429,
                retry_after: self.retry_after,
            });
        }
        self.active.set(active);
        let body = Response {
            origin: self,
            hold: false,
            stalled: false,
            bytes: self
                .data
                .slice(interval.start as usize..interval.end as usize),
        };
        sleep(Duration::from_millis(240)).await;
        Ok(DownloadResponse {
            range: Some(ResponseRange {
                interval,
                total: self.data.len() as u64,
            }),
            length: Some(interval.end - interval.start),
            representation: None,
            body,
        })
    }
}

#[test]
fn strict_origins_receive_one_excess_probe_then_reuse_the_accepted_capacity() {
    let data = Bytes::from(vec![7; 16 * 1024 * 1024]);
    let digest = sha1_smol::Sha1::from(&data).digest().to_string();
    for limit in [4, 5, 8, 16] {
        let (_, rejected, _) = paused(check_origin(limit, &data, &digest));
        assert_eq!(rejected, 1);
    }
}

#[test]
fn a_partial_group_keeps_the_capacity_confirmed_during_retry_after() {
    let data = Bytes::from(vec![7; 16 * 1024 * 1024]);
    let digest = sha1_smol::Sha1::from(&data).digest().to_string();
    for (limit, excess) in [(3, 2), (6, 3), (12, 1)] {
        let (_, rejected, _) = paused(check_origin(limit, &data, &digest));
        assert!((1..=excess).contains(&rejected));
    }
}

#[test]
fn larger_origins_get_a_bounded_probe_even_when_the_previous_group_fits_exactly() {
    let data = Bytes::from(vec![7; 32 * 1024 * 1024]);
    let digest = sha1_smol::Sha1::from(&data).digest().to_string();
    for limit in [9, 17, 24, 32, 33, 45] {
        let (_, rejected, _) = paused(check_origin(limit, &data, &digest));
        assert!(
            (1..=4).contains(&rejected),
            "{limit} slots, {rejected} rejections"
        );
    }
}

#[test]
fn a_tail_stall_after_the_cooldown_does_not_probe_a_full_origin_again() {
    let data = Bytes::from(vec![7; 32 * 1024 * 1024]);
    let digest = sha1_smol::Sha1::from(&data).digest().to_string();
    let (elapsed, rejected, _) = paused(check_origin(4, &data, &digest));
    assert_eq!(rejected, 1);
    assert!(elapsed > Duration::from_secs(34));
}

#[test]
fn one_accepted_connection_does_not_retry_every_cancelled_stripe() {
    let data = Bytes::from(vec![7; 6 * 1024 * 1024]);
    let digest = sha1_smol::Sha1::from(&data).digest().to_string();
    let (_, _, resumed) = paused(check_origin(1, &data, &digest));
    // The charged recovery and the contiguous unused part of the file.
    assert!(
        (1..=2).contains(&resumed.len()),
        "requests after cooldown: {resumed:?}"
    );
}

#[test]
fn a_single_file_can_rebalance_sub_megabyte_fragments_after_a_throttle() {
    let data = Bytes::from(vec![7; 16 * 1024 * 1024]);
    let digest = sha1_smol::Sha1::from(&data).digest().to_string();
    let (_, rejected, sizes) = paused(check_origin(5, &data, &digest));
    assert_eq!(rejected, 1);
    let share = sizes.iter().sum::<u64>().div_ceil(5);
    assert!(sizes.iter().all(|&n| n <= share), "{sizes:?}");
    assert!(sizes.iter().all(|&n| n >= 512 * 1024 / 3), "{sizes:?}");
}

#[test]
fn a_fast_rejection_without_a_wait_hint_still_counts_late_successes() {
    let data = Bytes::from(vec![7; 16 * 1024 * 1024]);
    let digest = sha1_smol::Sha1::from(&data).digest().to_string();
    for hint in [Some(Duration::ZERO), None] {
        let (time, rejected, _) = paused(throttled(4, &data, &digest, hint, Duration::ZERO));
        assert_eq!(rejected, 1);
        assert!(time < Duration::from_secs(40));
    }
}

#[test]
fn an_immediate_retry_leaves_time_for_confirmed_connections_to_retire() {
    let data = Bytes::from(vec![7; 16 * 1024 * 1024]);
    let digest = sha1_smol::Sha1::from(&data).digest().to_string();
    for hint in [Some(Duration::ZERO), None] {
        let (_, rejected, _) = paused(throttled(
            5,
            &data,
            &digest,
            hint,
            Duration::from_millis(850),
        ));
        assert_eq!(rejected, 1);
    }
}

async fn check_origin(limit: usize, data: &Bytes, digest: &str) -> (Duration, usize, Vec<u64>) {
    throttled(
        limit,
        data,
        digest,
        Some(Duration::from_secs(1)),
        Duration::ZERO,
    )
    .await
}

async fn throttled(
    limit: usize,
    data: &Bytes,
    digest: &str,
    retry_after: Option<Duration>,
    drain: Duration,
) -> (Duration, usize, Vec<u64>) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join(limit.to_string());
    let mut request = job(&dest, &[PRIMARY], data.len() as u64);
    request.sha1 = Some(digest);
    let server = Origin {
        data: data.clone(),
        limit,
        retry_after,
        drain,
        active: Cell::default(),
        recovered: Cell::default(),
        resumed: RefCell::default(),
        rejected: Cell::default(),
        rejections: Cell::default(),
    };
    let engine = DownloadEngine::default();
    tokio::time::timeout(Duration::from_secs(120), engine.download(&server, request))
        .await
        .unwrap()
        .unwrap();
    // The first interruption reserves half of the split budget so a
    // second rejection can still restore every outstanding sibling.
    let recovery = axlauncher_download_spi::DEFAULT_FILE_CONNECTIONS / 2;
    assert_eq!(server.recovered.get(), limit.min(recovery));
    assert_eq!(server.active.get(), 0);
    assert_eq!(engine.stats().active_connections, 0);
    assert!(std::fs::read(dest).unwrap().as_slice() == data.as_ref());
    (
        server.rejected.get().unwrap().elapsed(),
        server.rejections.get(),
        server.resumed.into_inner(),
    )
}
