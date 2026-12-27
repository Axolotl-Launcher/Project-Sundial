// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::retry_tests::{ALTERNATE, PRIMARY, SIZE, job, paused};
use crate::{DownloadEngine, DownloadPolicy, DownloadProtocol};
use axlauncher_network_spi::{
    DownloadBody, DownloadResponse, FetchError, Network, RangeRequest, ResponseRange,
};
use bytes::Bytes;
use std::cell::RefCell;
use std::num::NonZeroUsize;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
enum Reply {
    Moving,
    IdleBackup,
    WrongRange,
}

struct Stream {
    data: Bytes,
    primary: bool,
    reply: Reply,
    sent: usize,
}

impl DownloadBody for Stream {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, FetchError> {
        if self.data.is_empty() {
            return Ok(None);
        }
        let len = if self.primary && (self.sent < 20 * 2048 || self.reply == Reply::Moving) {
            tokio::time::sleep(Duration::from_millis(100)).await;
            2048
        } else if !self.primary && self.reply == Reply::IdleBackup {
            tokio::time::sleep(Duration::from_secs(30)).await;
            4096
        } else if !self.primary && self.sent < 32 * 1024 {
            2048
        } else {
            self.data.len()
        };
        let next = self.data.split_to(len.min(self.data.len()));
        self.sent += next.len();
        Ok(Some(next))
    }
}

struct Server {
    requests: RefCell<Vec<(String, u64)>>,
    data: Bytes,
    reply: Reply,
}

impl Network for Server {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }

    async fn open_download(
        &self,
        url: &str,
        _: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let mut interval = range.unwrap().interval;
        let primary = self.requests.borrow().is_empty();
        self.requests
            .borrow_mut()
            .push((url.to_owned(), interval.start));
        if !primary {
            tokio::time::sleep(Duration::from_millis(350)).await;
            interval.start += u64::from(self.reply == Reply::WrongRange);
        }
        Ok(DownloadResponse {
            range: Some(ResponseRange {
                interval,
                total: SIZE,
            }),
            length: Some(interval.end - interval.start),
            representation: None,
            body: Stream {
                primary,
                reply: self.reply,
                sent: 0,
                data: self
                    .data
                    .slice(interval.start as usize..interval.end as usize),
            },
        })
    }
}

async fn check(sources: &[&str], reply: Reply) {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("download");
    let server = Server {
        data: (0..SIZE)
            .map(|i| (i % 251) as u8)
            .collect::<Vec<_>>()
            .into(),
        reply,
        requests: RefCell::default(),
    };
    let hash = sha1_smol::Sha1::from(&server.data).digest().to_string();
    let engine = DownloadEngine::new(DownloadPolicy {
        connections_per_file: NonZeroUsize::MIN,
        ..DownloadPolicy::default()
    });
    let mut request = job(&dest, sources, SIZE);
    request.sha1 = Some(&hash);
    tokio::time::timeout(Duration::from_secs(10), engine.download(&server, request))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(dest).unwrap(), server.data);
    let calls = server.requests.into_inner();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0], (PRIMARY.to_owned(), 0));
    assert_eq!(calls[1].0, *sources.last().unwrap());
    assert!(calls[1].1 > 0 && calls[1].1 < 40 * 1024);
    let stats = engine.stats();
    assert_eq!(stats.hedges_won, u64::from(reply == Reply::Moving));
    assert_eq!(stats.active_connections, 0);
    assert_eq!(stats.hedges_active, 0);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_same_origin_retry_can_overtake_a_continuously_moving_segment() {
    paused(check(&[PRIMARY], Reply::Moving));
}
#[test]
fn delayed_peer_data_starts_at_its_requested_offset_and_catches_up() {
    paused(check(&[PRIMARY, ALTERNATE], Reply::Moving));
}
#[test]
fn stalled_backup_headers_do_not_cancel_a_moving_primary() {
    paused(check(&[PRIMARY, ALTERNATE], Reply::IdleBackup));
}
#[test]
fn a_mismatched_partial_response_cannot_replace_the_original() {
    paused(check(&[PRIMARY, ALTERNATE], Reply::WrongRange));
}

const KIB: u64 = 1024;

struct TailBody {
    data: Bytes,
    step: usize,
    fast_prefix: usize,
}

impl DownloadBody for TailBody {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, FetchError> {
        if self.data.is_empty() {
            return Ok(None);
        }
        let n = if self.fast_prefix > 0 {
            std::mem::take(&mut self.fast_prefix)
        } else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            self.step
        };
        Ok(Some(self.data.split_to(n.min(self.data.len()))))
    }
}

struct TailServer {
    data: Bytes,
    split: bool,
    calls: RefCell<Vec<axlauncher_network_spi::ByteRange>>,
}

impl Network for TailServer {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }

    fn download_host(&self, _: &str) -> axlauncher_network_spi::DownloadHost {
        axlauncher_network_spi::DownloadHost {
            kind: axlauncher_network_spi::HostKind::Mojang,
            limit: NonZeroUsize::MAX,
        }
    }

    async fn open_download(
        &self,
        _: &str,
        _: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let interval = range.unwrap().interval;
        self.calls.borrow_mut().push(interval);
        let data = self
            .data
            .slice(interval.start as usize..interval.end as usize);
        let mut step = data.len();
        let mut fast_prefix = 0;
        // Keep the initial five ranges live until the last startup sample.
        // The last of the five starts where the first range ends.
        let slow = self.calls.borrow()[0].end;
        let initial = self.split && self.calls.borrow().len() <= 5;
        if initial && interval.start == 0 {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        if initial && interval.start == slow {
            step = 1024;
        } else if initial {
            step = 16384;
        } else if self.split && interval.start > slow && interval.start < slow + 64 * KIB {
            // Return the requested interval only after startup has cut it.
            tokio::time::sleep(Duration::from_millis(1700)).await;
        } else if !self.split && interval.start == 0 {
            fast_prefix = data.len() - 48 * 1024;
            step = 256;
        } else if !self.split && interval.start < 512 * KIB {
            // The primary keeps writing while the same-origin backup connects.
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
        Ok(DownloadResponse {
            range: Some(ResponseRange {
                interval,
                total: self.data.len() as u64,
            }),
            length: Some(interval.end - interval.start),
            representation: None,
            body: TailBody {
                data,
                step,
                fast_prefix,
            },
        })
    }
}

async fn tail_case(split: bool) {
    let size = if split { 16 } else { 4 } * 1024 * KIB;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("download");
    let server = TailServer {
        data: (0..251)
            .map(|i| i as u8)
            .cycle()
            .take(size as usize)
            .collect::<Vec<_>>()
            .into(),
        calls: RefCell::default(),
        split,
    };
    let hash = sha1_smol::Sha1::from(&server.data).digest().to_string();
    let engine = DownloadEngine::new(DownloadPolicy {
        connections_per_file: NonZeroUsize::new(if split { 32 } else { 8 }).unwrap(),
        ..DownloadPolicy::default()
    });
    let mut request = job(&dest, &[PRIMARY], size);
    request.sha1 = Some(&hash);
    let written = std::sync::Arc::default();
    let download = engine.download_cancellable(
        &server,
        request,
        None,
        std::future::pending(),
        || true,
        &written,
    );
    // The largest healthy stripe can take over nine seconds at 160 KiB/s.
    // The orphaned prefix takes over a minute at 10 KiB/s.
    let deadline = Duration::from_secs(if split { 20 } else { 8 });
    let result = tokio::time::timeout(deadline, download).await;
    let calls = server.calls.into_inner();
    result
        .unwrap_or_else(|_| panic!("rescue did not finish: {calls:?}"))
        .unwrap();
    assert_eq!(std::fs::read(dest).unwrap(), server.data);
    assert_eq!(written.load(std::sync::atomic::Ordering::Relaxed), size);
    assert_eq!(engine.stats().hedges_won, 1);
    assert_eq!(engine.stats().active_connections, 0);
    assert_eq!(engine.stats().hedges_active, 0);
    assert_tail_requests(&calls, split);
}

fn assert_tail_requests(calls: &[axlauncher_network_spi::ByteRange], split: bool) {
    if split {
        let first = calls[4];
        assert_eq!(first.start, calls[0].end);
        let hedge = calls
            .iter()
            .position(|r| r.start > first.start && r.end == first.end)
            .unwrap();
        assert!(
            calls[hedge + 1..]
                .iter()
                .any(|r| r.start > calls[hedge].start && r.start < first.end)
        );
    } else {
        assert!(
            calls
                .iter()
                .any(|r| r.start > 464 * KIB && r.end == 512 * KIB)
        );
    }
}

#[test]
fn a_fast_prefix_cannot_hide_a_trickling_last_buffer() {
    paused(tail_case(false));
}

#[test]
fn a_split_during_backup_dispatch_does_not_orphan_the_slow_prefix() {
    paused(tail_case(true));
}
