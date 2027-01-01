// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    DownloadEngine, DownloadPolicy, DownloadProtocol,
    retry_tests::{ALTERNATE, PRIMARY, job, whole},
};
use axlauncher_network_spi::{
    ByteRange, DownloadBody, DownloadCandidate, DownloadObservation, DownloadResponse, FetchError,
    Gate, Network, RangeRequest, ResponseRange, Role, Tier,
};
use axlauncher_storage::DataDir;
use std::{cell::RefCell, num::NonZeroUsize, path::PathBuf};

const MCIM: &str = "https://mcim.invalid/file";
const TOTAL: u64 = 8 * 1024 * 1024;
#[derive(Clone, Copy, PartialEq)]
enum Fault {
    Healthy,
    FasterPeer,
    Conflict,
    BadInterval,
    Tampered,
    Open,
    PrimaryDown,
    PrimaryExpires,
    LeaderConflict,
}
struct Routes {
    fault: Fault,
    calls: RefCell<Vec<(String, Option<ByteRange>)>>,
    failures: RefCell<Vec<String>>,
    destination: PathBuf,
}
impl Network for Routes {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }
    fn download_host(&self, _: &str) -> axlauncher_network_spi::DownloadHost {
        use axlauncher_network_spi::{DownloadHost, HostKind};
        DownloadHost {
            kind: if self.fault == Fault::PrimaryExpires {
                HostKind::ContentCdn
            } else {
                HostKind::Other
            },
            limit: NonZeroUsize::MAX,
        }
    }
    fn download_candidates(
        &self,
        urls: &[&str],
        trusted: bool,
        _: Option<u64>,
    ) -> Vec<DownloadCandidate> {
        let mut list: Vec<_> = urls.iter().copied().map(DownloadCandidate::from).collect();
        if matches!(self.fault, Fault::FasterPeer | Fault::Conflict) && self.count(ALTERNATE) > 0 {
            list.reverse();
        }
        if self.fault == Fault::Open {
            list[1].gate = Gate::Open(std::time::Duration::from_secs(60));
        }
        if trusted {
            list.push(DownloadCandidate {
                tier: Tier::Fallback,
                community: true,
                role: Role::Mirror,
                ..DownloadCandidate::from(MCIM)
            });
        }
        list
    }
    fn download_estimate(&self, url: &str) -> axlauncher_network_spi::Estimate {
        let measured =
            matches!(self.fault, Fault::FasterPeer | Fault::Conflict) && self.count(ALTERNATE) > 0;
        axlauncher_network_spi::Estimate {
            bytes_per_second: measured.then_some(if url == ALTERNATE {
                15. * 1048576.
            } else {
                1048576.
            }),
            ..Default::default()
        }
    }
    fn observe_download(&self, url: &str, sample: DownloadObservation) {
        if matches!(sample, DownloadObservation::IntegrityMismatch) {
            self.failures.borrow_mut().push(url.into());
        }
    }
    async fn open_download(
        &self,
        url: &str,
        _: DownloadProtocol,
        range: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        assert!(!self.destination.exists());
        self.calls
            .borrow_mut()
            .push((url.into(), range.map(|r| r.interval)));
        if self.fault == Fault::PrimaryDown && url == PRIMARY {
            return Err(FetchError::HttpRetryable {
                status: 502,
                retry_after: None,
            });
        }
        if self.fault == Fault::PrimaryExpires && url == PRIMARY && self.count(PRIMARY) > 1 {
            return Err(FetchError::Rejected {
                status: 403,
                body: vec![],
            });
        }
        let peer = url == ALTERNATE;
        let byte = if peer && self.fault == Fault::Tampered {
            b'x'
        } else {
            b'a'
        };
        let Some(request) = range else {
            return Ok(whole(vec![byte; TOTAL as usize], false));
        };
        assert!(request.if_range.is_none());
        let mut interval = request.interval;
        let mut response = whole(vec![byte; (interval.end - interval.start) as usize], false);
        if peer && self.fault == Fault::BadInterval {
            interval.start += 1;
        }
        let conflict = peer && self.fault == Fault::Conflict
            || url == PRIMARY && self.fault == Fault::LeaderConflict;
        response.range = Some(ResponseRange {
            interval,
            total: TOTAL + u64::from(conflict),
        });
        Ok(response)
    }
}
impl Routes {
    fn count(&self, url: &str) -> usize {
        self.calls.borrow().iter().filter(|(u, _)| u == url).count()
    }
}
async fn run(fault: Fault, sources: &[&str]) -> Routes {
    let root = tempfile::tempdir().unwrap();
    let destination = root.path().join("output");
    let routes = Routes {
        fault,
        calls: RefCell::default(),
        failures: RefCell::default(),
        destination,
    };
    let engine = DownloadEngine::new(DownloadPolicy {
        connections_per_file: NonZeroUsize::new(4).unwrap(),
        ..DownloadPolicy::default()
    });
    engine.initialize_storage(DataDir::isolated(root.path()).unwrap());
    let bytes = vec![b'a'; TOTAL as usize];
    let digest = sha1_smol::Sha1::from(&bytes).digest().to_string();
    let mut request = job(&routes.destination, sources, TOTAL);
    request.sha1 = Some(&digest);
    engine.download(&routes, request).await.unwrap();
    assert_eq!(std::fs::read(&routes.destination).unwrap(), bytes);
    assert_eq!(engine.stats().active_connections, 0);
    routes
}
#[tokio::test]
async fn healthy_primaries_share_ranges_without_contacting_mcim() {
    let routes = run(Fault::Healthy, &[PRIMARY, ALTERNATE]).await;
    assert!(routes.count(PRIMARY) > 0 && routes.count(ALTERNATE) > 0);
    assert_eq!(routes.count(MCIM), 0);
    assert!(routes.calls.borrow().iter().all(|(_, r)| r.is_some()));
    let singleton = run(Fault::Healthy, &[PRIMARY]).await;
    assert!(singleton.count(PRIMARY) > 1);
    assert_eq!(singleton.count(MCIM), 0);
}
#[tokio::test]
async fn new_ranges_follow_the_measured_leader_after_the_initial_round() {
    let routes = run(Fault::FasterPeer, &[PRIMARY, ALTERNATE]).await;
    assert_eq!(routes.count(PRIMARY), 1);
    assert!(routes.count(ALTERNATE) > 1);
    assert_eq!(routes.count(MCIM), 0);
}
#[tokio::test]
async fn a_wrong_interval_retires_the_peer_for_this_file() {
    let routes = run(Fault::BadInterval, &[PRIMARY, ALTERNATE]).await;
    assert_eq!(routes.count(ALTERNATE), 1);
    assert_eq!(routes.count(MCIM), 0);
    assert!(routes.calls.borrow().iter().all(|(_, r)| r.is_some()));
}

#[tokio::test]
async fn stale_totals_do_not_retire_a_peer_or_the_only_source() {
    let routes = run(Fault::Conflict, &[PRIMARY, ALTERNATE]).await;
    assert!(routes.count(ALTERNATE) > 1);
    assert_eq!(routes.count(MCIM), 0);
    assert!(routes.calls.borrow().iter().all(|(_, r)| r.is_some()));

    let routes = run(Fault::LeaderConflict, &[PRIMARY]).await;
    assert!(routes.count(PRIMARY) > 1);
    assert_eq!(routes.count(MCIM), 0);
    assert!(routes.calls.borrow().iter().all(|(_, r)| r.is_some()));
}
#[tokio::test]
async fn same_length_tampering_requires_a_clean_verified_winner() {
    let routes = run(Fault::Tampered, &[PRIMARY, ALTERNATE]).await;
    assert!(
        routes
            .calls
            .borrow()
            .iter()
            .any(|(u, r)| u == ALTERNATE && r.is_some())
    );
    assert!(
        routes
            .calls
            .borrow()
            .iter()
            .any(|(u, r)| u == PRIMARY && r.is_none())
    );
    assert_eq!(routes.failures.borrow().as_slice(), [ALTERNATE]);
    assert!(routes.failures.borrow().iter().all(|u| u != PRIMARY));
    assert_eq!(routes.count(MCIM), 0);
}
#[tokio::test]
async fn open_origins_are_skipped_and_a_server_failure_unlocks_fallback() {
    let routes = run(Fault::Open, &[PRIMARY, ALTERNATE]).await;
    assert_eq!(routes.count(ALTERNATE) + routes.count(MCIM), 0);
    let routes = run(Fault::PrimaryDown, &[PRIMARY]).await;
    assert!(routes.count(MCIM) > 0);
}

#[tokio::test]
async fn a_healthy_second_cdn_can_finish_after_the_first_accepts_one_range() {
    let root = tempfile::tempdir().unwrap();
    let routes = Routes {
        fault: Fault::PrimaryExpires,
        calls: RefCell::default(),
        failures: RefCell::default(),
        destination: root.path().join("file"),
    };
    let bytes = vec![b'a'; TOTAL as usize];
    let digest = sha1_smol::Sha1::from(&bytes).digest().to_string();
    let mut request = job(&routes.destination, &[PRIMARY, ALTERNATE], TOTAL);
    request.sha1 = Some(&digest);
    let engine = DownloadEngine::default();
    engine.download(&routes, request).await.unwrap();
    assert!(routes.count(PRIMARY) > 1);
    assert!((1..=11).contains(&routes.count(ALTERNATE)));
    assert!(
        routes
            .calls
            .borrow()
            .iter()
            .all(|(_, range)| range.is_some())
    );
    assert_eq!(std::fs::read(&routes.destination).unwrap(), bytes);
    assert_eq!(engine.stats().active_connections, 0);
}
