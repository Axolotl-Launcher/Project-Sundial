// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    DownloadEngine, DownloadProtocol,
    retry_tests::{ALTERNATE, PRIMARY, job, paused, whole},
};
use axlauncher_network_spi::{
    DownloadBody, DownloadCandidate, DownloadObservation, DownloadResponse, FetchError, Network,
    RangeRequest, Role, Tier,
};
use std::cell::RefCell;
use std::time::Duration;
const MIRROR: &str = "https://community.invalid/file";
#[derive(Default)]
struct Routes {
    calls: RefCell<Vec<String>>,
    lost: RefCell<Vec<String>>,
    size: usize,
    events: RefCell<Vec<axlauncher_network_spi::DownloadEvent>>,
    backup_started: Option<tokio::sync::Notify>,
}
impl Network for Routes {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }
    fn download_candidates(
        &self,
        sources: &[&str],
        trusted: bool,
        _: Option<u64>,
    ) -> Vec<DownloadCandidate> {
        let mut items: Vec<_> = sources
            .iter()
            .copied()
            .map(DownloadCandidate::from)
            .collect();
        if trusted {
            items.push(DownloadCandidate {
                tier: Tier::Fallback,
                role: Role::Mirror,
                community: true,
                ..DownloadCandidate::from(MIRROR)
            });
        }
        items
    }
    const DOWNLOAD_EVENT: fn(&Self, axlauncher_network_spi::DownloadEvent) =
        |routes, event| routes.events.borrow_mut().push(event);
    fn observe_download(&self, url: &str, sample: DownloadObservation) {
        if matches!(sample, DownloadObservation::LostRace) {
            self.lost.borrow_mut().push(url.to_owned());
        }
    }
    async fn open_download(
        &self,
        url: &str,
        _: DownloadProtocol,
        _: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        self.calls.borrow_mut().push(url.to_owned());
        if url == PRIMARY {
            tokio::time::sleep(Duration::from_secs(60)).await;
        } else if let Some(started) = &self.backup_started {
            started.notify_one();
            return std::future::pending().await;
        }
        Ok(whole(vec![42; self.size], false))
    }
}
#[test]
fn a_slow_primary_uses_another_primary_before_a_community_mirror() {
    paused(async {
        run(&[PRIMARY, ALTERNATE], ALTERNATE, 1024).await;
        run(&[PRIMARY], MIRROR, 128 * 1024).await;
    });
}
async fn run(sources: &[&str], winner: &str, size: usize) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("file");
    let network = Routes {
        size,
        ..Routes::default()
    };
    let engine = DownloadEngine::default();
    let bytes = vec![42; size];
    let hash = sha1_smol::Sha1::from(&bytes).digest().to_string();
    let mut request = job(&dest, sources, size as u64);
    request.sha1 = Some(&hash);
    engine.download(&network, request).await.unwrap();
    assert_eq!(network.calls.take(), [PRIMARY, winner]);
    assert_eq!(network.lost.take(), [PRIMARY]);
    use axlauncher_network_spi::DownloadEvent;
    assert_eq!(
        network.events.take(),
        [DownloadEvent::HedgeStarted, DownloadEvent::HedgeWon]
    );
    assert_eq!(std::fs::read(dest).unwrap(), bytes);
    assert_eq!(engine.stats().active_connections, 0);
    assert_eq!(engine.stats().hedges_active, 0);
    assert_eq!(engine.stats().hedges_won, 1);
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}

struct Tail {
    calls: RefCell<Vec<(String, u64)>>,
    total: u64,
    fail_primary: bool,
}
struct Body {
    bytes: Option<bytes::Bytes>,
    stall: bool,
    fail_primary: bool,
}
impl DownloadBody for Body {
    async fn next_chunk(&mut self) -> Result<Option<bytes::Bytes>, FetchError> {
        if self.fail_primary && self.stall && self.bytes.is_none() {
            tokio::time::sleep(Duration::from_secs(5)).await;
            return Err(FetchError::Retryable("primary reset".into()));
        }
        if self.fail_primary && !self.stall && self.bytes.is_some() {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        if self.bytes.is_none() && self.stall {
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
        Ok(self.bytes.take())
    }
}
impl Network for Tail {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }
    async fn open_download(
        &self,
        url: &str,
        _: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let interval = range.unwrap().interval;
        let stall = url == PRIMARY;
        self.calls
            .borrow_mut()
            .push((url.to_owned(), interval.start));
        let length = interval.end - interval.start;
        let n = if !stall {
            length
        } else if self.fail_primary {
            1 << 20
        } else {
            1024
        };
        Ok(DownloadResponse {
            length: Some(length),
            range: Some(axlauncher_network_spi::ResponseRange {
                interval,
                total: self.total + u64::from(!stall),
            }),
            representation: None,
            body: Body {
                bytes: Some(vec![42; n as usize].into()),
                stall,
                fail_primary: self.fail_primary,
            },
        })
    }
}
#[test]
fn trusted_ranges_move_only_the_unwritten_suffix() {
    paused(async {
        check_tail(1024 * 1024 + 1, false).await;
        check_tail(2 * 1024 * 1024, false).await;
    });
}
#[test]
fn a_primary_reset_does_not_cancel_an_open_tail_backup() {
    paused(check_tail((1 << 20) + 65536, true));
}

async fn check_tail(size: u64, fail_primary: bool) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("file");
    let network = Tail {
        total: size,
        fail_primary,
        calls: RefCell::default(),
    };
    let engine = DownloadEngine::new(crate::DownloadPolicy {
        connections_per_file: std::num::NonZeroUsize::MIN,
        ..crate::DownloadPolicy::default()
    });
    let bytes = vec![42; size as usize];
    let hash = sha1_smol::Sha1::from(&bytes).digest().to_string();
    let mut request = job(&dest, &[PRIMARY, ALTERNATE], size);
    request.sha1 = Some(&hash);
    tokio::time::timeout(Duration::from_secs(10), engine.download(&network, request))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        network.calls.take(),
        [
            (PRIMARY.to_owned(), 0),
            (
                ALTERNATE.to_owned(),
                if fail_primary { 1 << 20 } else { 1024 }
            )
        ]
    );
    assert_eq!(std::fs::read(dest).unwrap(), bytes);
    assert_eq!(engine.stats().active_connections, 0);
    assert_eq!(engine.stats().hedges_active, 0);
    assert_eq!(engine.stats().hedges_won, 1);
}

#[test]
fn a_failed_tail_read_retains_its_error_and_releases_the_buffer() {
    use crate::transfer::{TransferError, TransferResources};
    use std::num::NonZeroUsize;
    paused(async {
        let resources = TransferResources::new(NonZeroUsize::MIN, NonZeroUsize::MIN, None);
        let mut body = whole(vec![0], true).body;
        assert!(matches!(
            resources.read_tail(&mut body, 2).await,
            Err(TransferError::Body(FetchError::Retryable(reason))) if reason == "connection interrupted"
        ));
        assert!(matches!(
            resources.read_tail(&mut None, 2).await,
            Err(TransferError::RangeUnavailable)
        ));
    });
}

#[test]
fn cancelling_a_speculative_transfer_releases_the_active_gauge_without_a_win() {
    paused(async {
        let engine = DownloadEngine::default();
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("file");
        let network = Routes {
            backup_started: Some(tokio::sync::Notify::new()),
            ..Routes::default()
        };
        let request = job(&path, &[PRIMARY, ALTERNATE], 1024);
        let mut download = Box::pin(engine.download(&network, request));
        tokio::select! {
            () = network.backup_started.as_ref().unwrap().notified() => {}
            result = &mut download => panic!("unexpected completion {result:?}"),
        }
        assert_eq!(engine.stats().hedges_active, 1);
        drop(download);
        assert_eq!(engine.stats().hedges_active, 0);
        assert_eq!(engine.stats().hedges_won, 0);
    });
}

#[derive(Default)]
struct Faults {
    starts: std::cell::Cell<usize>,
    slow: bool,
    second_stalls: bool,
    timeouts: std::cell::Cell<usize>,
}
struct Drip {
    stall: bool,
    bytes: usize,
}
impl DownloadBody for Drip {
    async fn next_chunk(&mut self) -> Result<Option<bytes::Bytes>, FetchError> {
        if self.bytes == 0 {
            return Ok(None);
        }
        if self.stall {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let count = self.bytes.min(if self.stall { 2048 } else { 65536 });
        self.bytes -= count;
        Ok(Some(vec![42; count].into()))
    }
}
impl Network for Faults {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }
    fn download_estimate(&self, url: &str) -> axlauncher_network_spi::Estimate {
        axlauncher_network_spi::Estimate {
            empirical: url == PRIMARY,
            ..Default::default()
        }
    }
    fn observe_download(&self, _: &str, sample: DownloadObservation) {
        if matches!(sample, DownloadObservation::AttemptTimeout(_)) {
            self.timeouts.set(self.timeouts.get() + 1);
        }
    }
    async fn open_download(
        &self,
        url: &str,
        _: DownloadProtocol,
        _: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        if url == PRIMARY {
            self.starts.set(self.starts.get() + 1);
        }
        if (url == PRIMARY && !self.slow) || self.second_stalls && url == ALTERNATE {
            return std::future::pending().await;
        }
        let bytes = if self.slow { 1 << 20 } else { 1024 };
        Ok(DownloadResponse {
            length: Some(bytes as u64),
            range: None,
            representation: None,
            body: Drip {
                stall: url == PRIMARY,
                bytes,
            },
        })
    }
}

#[tokio::test]
async fn cold_admissions_leave_room_for_a_healthy_alternate() {
    let root = tempfile::tempdir().unwrap();
    let network = Faults::default();
    let engine = DownloadEngine::default();
    engine.set_connection_limit(std::num::NonZeroUsize::new(4).unwrap());
    let hash = sha1_smol::Sha1::from([42; 1024]).digest().to_string();
    let jobs = (0..24).map(async |i| {
        let path = root.path().join(i.to_string());
        let mut j = job(&path, &[PRIMARY, ALTERNATE], 1024);
        j.sha1 = Some(&hash);
        engine.download(&network, j).await.unwrap();
    });
    tokio::time::timeout(Duration::from_secs(4), futures::future::join_all(jobs))
        .await
        .unwrap();
    assert!(network.starts.get() <= 4);
    assert!(engine.stats().hedges_won > 0);
}
#[tokio::test]
async fn sustained_twenty_kib_per_second_can_switch_before_five_seconds() {
    let root = tempfile::tempdir().unwrap();
    let network = Faults {
        slow: true,
        ..Default::default()
    };
    let engine = DownloadEngine::default();
    let dest = root.path().join("slow");
    let request = job(&dest, &[PRIMARY, ALTERNATE], 1 << 20);
    tokio::time::timeout(Duration::from_secs(5), engine.download(&network, request))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(engine.stats().hedges_won, 1);
}
#[test]
fn tiny_attempt_deadlines_report_health_before_dropping_the_open() {
    paused(async {
        let root = tempfile::tempdir().unwrap();
        let network = Faults::default();
        let engine = DownloadEngine::default();
        let dest = root.path().join("timeout");
        let request = job(&dest, &[PRIMARY], 1024);
        assert!(engine.download(&network, request).await.is_err());
        assert!(network.timeouts.get() > 0);
    });
}

#[test]
fn stalled_backup_releases_its_slot_before_the_second_hedge() {
    paused(async {
        let root = tempfile::tempdir().unwrap();
        let network = Faults {
            second_stalls: true,
            ..Faults::default()
        };
        let engine = DownloadEngine::default();
        let path = root.path().join("file");
        let request = job(&path, &[PRIMARY, ALTERNATE, MIRROR], 1024);
        engine.download(&network, request).await.unwrap();
        assert_eq!(engine.stats().hedges_won, 1);
        assert_eq!(engine.stats().hedges_active, 0);
    });
}
