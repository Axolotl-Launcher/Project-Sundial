// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::retry_tests::{PRIMARY, job, paused};
use crate::{DownloadEngine, DownloadPolicy, DownloadProtocol};
use axlauncher_network_spi::{
    ByteRange, DownloadBody, DownloadResponse, FetchError, Network, RangeRequest, ResponseRange,
};
use axlauncher_storage::DataDir;
use bytes::Bytes;
use std::cell::{Cell, RefCell};
use std::time::Duration;

const MIB: u64 = 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Normal,
    SlowHeader,
    WholeRace,
    Eager,
    IgnoreRange,
    StalledWhole,
    UnboundedWhole,
    SlowCdn,
    StaleTotal,
    ThrottleFirst,
    WrongFirst,
    BusyBatch,
}

struct TimedBody(Option<Bytes>, Duration);

impl DownloadBody for TimedBody {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, FetchError> {
        if self.0.is_some() {
            tokio::time::sleep(self.1).await;
        }
        Ok(self.0.take())
    }
}

#[derive(Default)]
struct Trace {
    calls: Vec<Option<ByteRange>>,
    peak: usize,
}

struct Fixture<'a> {
    mode: Case,
    engine: &'a DownloadEngine,
    trace: RefCell<Trace>,
    data: Bytes,
    started: tokio::sync::Notify,
    whole_ready: Cell<bool>,
}

impl<'a> Fixture<'a> {
    fn new(mode: Case, data: Bytes, engine: &'a DownloadEngine) -> Self {
        Self {
            mode,
            engine,
            trace: RefCell::default(),
            data,
            started: tokio::sync::Notify::new(),
            whole_ready: Cell::new(false),
        }
    }

    fn response(
        &self,
        first: bool,
        range: Option<RangeRequest<'_>>,
    ) -> DownloadResponse<TimedBody> {
        let range = range.filter(|_| {
            !matches!(
                self.mode,
                Case::IgnoreRange | Case::StalledWhole | Case::UnboundedWhole
            )
        });
        let total = self.data.len() as u64;
        let interval = range.map_or(
            ByteRange {
                start: 0,
                end: total,
            },
            |r| r.interval,
        );
        let data = self
            .data
            .slice(interval.start as usize..interval.end as usize);
        let mut returned = interval;
        if first && self.mode == Case::WrongFirst {
            returned.start += 1;
        }
        DownloadResponse {
            range: range.map(|_| ResponseRange {
                interval: returned,
                total: match self.mode {
                    Case::StaleTotal if first => total + 1,
                    Case::StaleTotal | Case::SlowCdn => total - 1,
                    _ => total,
                },
            }),
            length: Some(interval.end - interval.start),
            representation: None,
            body: TimedBody(
                Some(data),
                if first && self.mode == Case::StalledWhole {
                    Duration::from_secs(25)
                } else {
                    Duration::from_millis(40)
                },
            ),
        }
    }
}

impl Network for Fixture<'_> {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }
    fn download_host(&self, _: &str) -> axlauncher_network_spi::DownloadHost {
        use axlauncher_network_spi::{DownloadHost, HostKind};
        DownloadHost {
            kind: if matches!(
                self.mode,
                Case::Eager
                    | Case::IgnoreRange
                    | Case::StalledWhole
                    | Case::UnboundedWhole
                    | Case::BusyBatch
                    | Case::SlowCdn
                    | Case::StaleTotal
                    | Case::ThrottleFirst
                    | Case::WrongFirst
            ) {
                HostKind::ContentCdn
            } else {
                HostKind::Other
            },
            limit: std::num::NonZeroUsize::MAX,
        }
    }
    async fn open_download(
        &self,
        _: &str,
        _: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let first = {
            let mut trace = self.trace.borrow_mut();
            trace.peak = trace.peak.max(self.engine.stats().active_connections);
            trace.calls.push(range.map(|r| r.interval));
            trace.calls.len() == 1
        };
        if self.mode == Case::BusyBatch {
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        if first && self.mode == Case::ThrottleFirst {
            return Err(FetchError::HttpRetryable {
                status: 429,
                retry_after: Some(Duration::from_secs(1)),
            });
        }
        if first && matches!(self.mode, Case::SlowHeader | Case::SlowCdn) {
            tokio::time::sleep(Duration::from_secs(25)).await;
        }
        if first && self.mode == Case::WholeRace {
            self.started.notified().await;
        }
        if range.is_none() {
            self.started.notify_one();
            tokio::time::sleep(Duration::from_millis(250)).await;
            self.whole_ready.set(true);
        }
        Ok(self.response(first, range))
    }
}

async fn scenario(case: Case, size: u64, width: usize) -> Trace {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("verified");
    let engine = DownloadEngine::new(DownloadPolicy {
        connections_per_file: std::num::NonZeroUsize::new(width).unwrap(),
        ..Default::default()
    });
    engine.initialize_storage(DataDir::isolated(root.path()).unwrap());
    let data: Bytes = (0..size)
        .map(|i| (i % 251) as u8)
        .collect::<Vec<_>>()
        .into();
    let hash = sha1_smol::Sha1::from(&data).digest().to_string();
    let server = Fixture::new(case, data, &engine);
    let mut task = job(&dest, &[PRIMARY], size);
    if case == Case::UnboundedWhole {
        task.size = Some(8 * MIB);
    }
    task.sha1 = Some(&hash);
    tokio::time::timeout(Duration::from_secs(12), engine.download(&server, task))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(dest).unwrap(), server.data);
    assert_eq!(
        server.whole_ready.get(),
        matches!(case, Case::WrongFirst | Case::StalledWhole)
    );
    assert_eq!(engine.stats().active_connections, 0);
    assert_eq!(engine.stats().hedges_active, 0);
    if matches!(case, Case::SlowHeader | Case::SlowCdn) {
        assert_eq!(engine.stats().hedges_won, 1);
    }
    server.trace.into_inner()
}

fn disjoint(calls: &[Option<ByteRange>], width: usize, size: u64) {
    assert_eq!(calls.len(), width, "{calls:?}");
    let mut ranges: Vec<_> = calls.iter().copied().map(Option::unwrap).collect();
    ranges.sort_by_key(|r| r.start);
    let mut cursor = 0;
    for interval in ranges {
        assert_eq!(interval.start, cursor);
        assert!(interval.end > cursor);
        cursor = interval.end;
    }
    assert_eq!(cursor, size);
}

#[test]
fn fresh_persistent_staging_uses_the_full_split_budget() {
    let trace = paused(scenario(Case::Normal, 8 * MIB, 16));
    disjoint(&trace.calls, 16, 8 * MIB);
}

#[test]
fn a_header_timeout_can_yield_to_a_verified_same_origin_segment() {
    let calls = paused(scenario(Case::SlowHeader, 8 * MIB, 16)).calls;
    assert_eq!(calls.len(), 17, "{calls:?}");
    assert_eq!(calls.last(), calls.first());
}

#[test]
fn a_late_valid_range_releases_a_whole_file_race_before_its_body_arrives() {
    let calls = paused(scenario(Case::WholeRace, 2 * MIB, 4)).calls;
    assert_eq!(calls.iter().filter(|r| r.is_none()).count(), 1);
    assert!(calls[0].is_some());
}

#[test]
fn recognized_hosts_can_start_a_verified_medium_file_with_disjoint_requests() {
    let trace = paused(scenario(Case::Eager, 2 * MIB, 64));
    assert_eq!(trace.peak, 8);
    disjoint(&trace.calls, 8, 2 * MIB);
}

#[test]
fn an_ignored_range_reuses_the_whole_response_before_fanning_out() {
    let trace = paused(scenario(Case::IgnoreRange, 6 * MIB, 64));
    assert_single_range(&trace);
}

#[test]
fn a_fresh_persistent_download_reuses_an_ignored_range() {
    let trace = paused(scenario(Case::IgnoreRange, 8 * MIB, 64));
    assert_single_range(&trace);
}

#[test]
fn a_slow_whole_response_to_the_first_range_can_still_be_hedged() {
    let trace = paused(scenario(Case::StalledWhole, 6 * MIB, 64));
    assert!(
        matches!(trace.calls.as_slice(), [Some(_), None]),
        "{:?}",
        trace.calls
    );
}

#[test]
fn a_whole_response_can_exceed_the_resume_journal_without_another_request() {
    let trace = paused(scenario(Case::UnboundedWhole, 8 * MIB + 1, 64));
    assert_single_range(&trace);
}

fn assert_single_range(trace: &Trace) {
    assert!(
        matches!(trace.calls.as_slice(), [Some(r)] if r.start == 0),
        "{:?}",
        trace.calls
    );
    assert_eq!(trace.peak, 1);
}

#[test]
fn stale_cdn_totals_keep_verified_stripes_parallel() {
    let trace = paused(scenario(Case::StaleTotal, 2 * MIB, 64));
    assert_eq!(trace.peak, 8);
    disjoint(&trace.calls, 8, 2 * MIB);
}

#[test]
fn slow_initial_cdn_headers_do_not_block_every_stripe() {
    let trace = paused(scenario(Case::SlowCdn, 8 * MIB, 16));
    assert_eq!(trace.calls[0], trace.calls[1]);
    disjoint(&trace.calls[1..], 16, 8 * MIB);
}

#[test]
fn a_rejected_first_stripe_is_still_pending_after_the_throttle() {
    let trace = paused(scenario(Case::ThrottleFirst, 6 * MIB, 64));
    assert_eq!(trace.calls[1].unwrap().start, 0);
}

#[test]
fn wrong_initial_range_headers_do_not_release_the_other_stripes() {
    let trace = paused(scenario(Case::WrongFirst, 6 * MIB, 64));
    assert!(matches!(trace.calls.as_slice(), [Some(_), None]));
}

#[test]
fn parallel_start_observes_an_explicit_lower_file_limit() {
    let trace = paused(scenario(Case::Eager, 2 * MIB, 2));
    assert_eq!(trace.peak, 2, "{:?}", trace.calls);
    // A finished slot can split the other range again after the initial pair.
    disjoint(&trace.calls[..2], 2, 2 * MIB);
}

async fn tiny_batch(count: usize) -> usize {
    let root = tempfile::tempdir().unwrap();
    let engine = DownloadEngine::default();
    let server = Fixture::new(Case::BusyBatch, Bytes::from(vec![7; 32 * 1024]), &engine);
    let hash = sha1_smol::Sha1::from(&server.data).digest().to_string();
    let files = (0..count).map(|i| {
        let dest = root.path().join(format!("file-{i}"));
        let (server, engine, hash) = (&server, &engine, &hash);
        async move {
            let mut task = job(&dest, &[PRIMARY], server.data.len() as u64);
            task.purpose = axlauncher_download_spi::DownloadPurpose::PackFile;
            task.sha1 = Some(hash);
            engine.download(server, task).await.unwrap();
            assert_eq!(std::fs::read(dest).unwrap(), server.data);
        }
    });
    futures::future::join_all(files).await;
    assert_eq!(engine.stats().active_connections, 0);
    server.trace.into_inner().calls.len()
}

#[test]
fn a_busy_tiny_batch_prioritizes_distinct_files_over_same_origin_hedges() {
    assert_eq!(paused(tiny_batch(32)), 32);
}

#[test]
fn a_lone_small_pack_file_can_still_hedge_a_slow_origin() {
    assert_eq!(paused(tiny_batch(1)), 2);
}
