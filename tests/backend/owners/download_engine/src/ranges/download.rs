// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::DownloadEngine;
use crate::retry_tests::{PRIMARY, job, paused};
use axlauncher_network_spi::{
    ByteRange, DownloadBody, DownloadHost, DownloadProtocol, DownloadResponse, FetchError,
    HostKind, Network, RangeRequest, ResponseRange,
};
use axlauncher_storage::DataDir;
use bytes::Bytes;
use std::cell::RefCell;
use std::num::NonZeroUsize;
use std::sync::Arc;
use tokio::sync::Barrier;
use tokio::time::{Duration, Instant};

const SIZE: u64 = 8 * 1024 * 1024;
const WIDTH: usize = 16;
const PREFIX: u64 = 128 * 1024;

struct Body {
    data: Option<Bytes>,
    barrier: Option<Arc<Barrier>>,
}

impl DownloadBody for Body {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, FetchError> {
        if let Some(data) = self.data.take() {
            return Ok(Some(data));
        }
        if let Some(barrier) = &self.barrier {
            barrier.wait().await;
            return std::future::pending().await;
        }
        Ok(None)
    }
}

struct Throttled {
    data: Bytes,
    width: usize,
    waves: Vec<(usize, Arc<Barrier>)>,
    calls: RefCell<Vec<(Instant, ByteRange)>>,
}

impl Throttled {
    fn wave(&self, index: usize) -> Option<&(usize, Arc<Barrier>)> {
        self.waves.iter().find(|(last, _)| index <= *last)
    }
}

impl Network for Throttled {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }

    fn download_host(&self, _: &str) -> DownloadHost {
        DownloadHost {
            kind: HostKind::Mojang,
            limit: NonZeroUsize::new(self.width).unwrap(),
        }
    }

    async fn open_download(
        &self,
        _: &str,
        _: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let interval = range.expect("no whole-file restart").interval;
        self.calls.borrow_mut().push((Instant::now(), interval));
        let index = self.calls.borrow().len();
        let wave = self.wave(index);
        if let Some((last, barrier)) = wave
            && *last == index
        {
            // Hold the rejection until every sibling has committed its prefix.
            barrier.wait().await;
            return Err(FetchError::HttpRetryable {
                status: 429,
                retry_after: Some(Duration::from_secs(2)),
            });
        }
        let end = if wave.is_some() {
            // Each sibling must still have an unfinished suffix to resume.
            assert!(interval.end - interval.start > PREFIX, "{interval:?}");
            interval.start + PREFIX
        } else {
            interval.end
        };
        Ok(DownloadResponse {
            range: Some(ResponseRange {
                interval,
                total: self.data.len() as u64,
            }),
            length: Some(interval.end - interval.start),
            representation: None,
            body: Body {
                data: Some(self.data.slice(interval.start as usize..end as usize)),
                barrier: wave.map(|(_, barrier)| barrier.clone()),
            },
        })
    }
}

async fn check_resume(persistent: bool, twice: bool) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("game.jar");
    let engine = DownloadEngine::default();
    if persistent {
        engine.initialize_storage(DataDir::isolated(root.path()).unwrap());
    }
    let width = if twice { WIDTH * 2 } else { WIDTH };
    let size = if twice { SIZE * 2 } else { SIZE };
    let mut waves = vec![(width, Arc::new(Barrier::new(width)))];
    if twice {
        waves.push((width + width / 2, Arc::new(Barrier::new(width / 2))));
    }
    let server = Throttled {
        data: Bytes::from(vec![7; size as usize]),
        calls: RefCell::default(),
        width,
        waves,
    };
    let digest = sha1_smol::Sha1::from(&server.data).digest().to_string();
    let mut request = job(&dest, &[PRIMARY], size);
    request.sha1 = Some(&digest);
    tokio::time::timeout(Duration::from_secs(12), engine.download(&server, request))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(dest).unwrap(), server.data);
    assert_eq!(engine.stats().active_connections, 0);
    let calls = server.calls.into_inner();
    let mut offset = 0;
    for (end, _) in server.waves {
        let (before, after) = calls.split_at(end);
        let wave = &before[offset..];
        let (rejection, initial) = wave.split_last().unwrap();
        check_bounds(rejection.0, initial, after);
        offset = end;
    }
    let resumed = &calls[offset..];
    assert!(resumed.len() >= width - 1);
    assert!(resumed.len() < width + 12);
    for (index, (_, range)) in resumed.iter().enumerate() {
        for (_, earlier) in &resumed[..index] {
            assert!(range.end <= earlier.start || earlier.end <= range.start);
        }
    }
}

fn check_bounds(
    rejected: Instant,
    initial: &[(Instant, ByteRange)],
    resumed: &[(Instant, ByteRange)],
) {
    let earliest = rejected + Duration::from_secs(2);
    for (at, range) in resumed {
        assert!(*at >= earliest);
        for (_, prior) in initial {
            assert!(range.end <= prior.start || range.start >= prior.start + PREFIX);
        }
    }
}

#[test]
fn a_throttle_resumes_all_suspended_ranges_in_temporary_staging() {
    paused(check_resume(false, false));
}

#[test]
fn a_throttle_resumes_all_gaps_in_the_persistent_journal() {
    paused(check_resume(true, false));
}

#[test]
fn consecutive_throttles_preserve_each_committed_prefix_in_the_journal() {
    paused(check_resume(true, true));
}

#[test]
fn consecutive_throttles_preserve_temporary_gaps_without_restarting() {
    paused(check_resume(false, true));
}
