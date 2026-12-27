// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::DownloadEngine;

#[path = "candidates/race.rs"]
mod race;

fn resources(engine: &DownloadEngine) -> SourceResources<'_> {
    SourceResources::new(
        &engine.policy,
        &engine.resources,
        &engine.hosts,
        &engine.connection_shares,
        None,
    )
}
use crate::verify::{Verification, trusted};
use axlauncher_download_spi::{DownloadPurpose, ExtraDigest};
use axlauncher_network_spi::{Phase, Role};
use std::num::NonZeroUsize;
const OFFICIAL: &str = "https://official.test/artifact";
const MIRROR: &str = "https://mirror.test/artifact";
struct NetworkFixture;
impl Network for NetworkFixture {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }
    fn download_host(&self, _: &str) -> axlauncher_network_spi::DownloadHost {
        axlauncher_network_spi::DownloadHost {
            kind: axlauncher_network_spi::HostKind::Other,
            limit: NonZeroUsize::MIN,
        }
    }
}
fn job() -> DownloadJob<'static> {
    DownloadJob {
        sources: &[OFFICIAL],
        sha1: None,
        sha1_alternatives: &[],
        size: None,
        destination: std::path::Path::new("file"),
        purpose: DownloadPurpose::PackFile,
    }
}
fn pair(tier: Tier) -> Vec<DownloadCandidate> {
    let mut mirror = DownloadCandidate::from(MIRROR);
    mirror.role = Role::Mirror;
    mirror.tier = tier;
    mirror.community = true;
    vec![mirror, DownloadCandidate::from(OFFICIAL)]
}
#[test]
fn md5_alone_never_authorizes_mirroring() {
    assert!(!trusted(
        job(),
        Some(&Verification::Digest(ExtraDigest::Md5([0; 16])))
    ));
    assert!(trusted(
        job(),
        Some(&Verification::Digest(ExtraDigest::sha512([0; 64])))
    ));
}
#[test]
fn saturated_mirror_does_not_block_an_official_slot() {
    let engine = DownloadEngine::default();
    let _held = engine
        .hosts
        .for_key("mirror.test".to_string(), NonZeroUsize::MIN)
        .try_lease()
        .unwrap();
    let mut candidates = Candidates::new(job(), true);
    let (chosen, _) = candidates
        .select(&resources(&engine), &NetworkFixture, pair(Tier::Primary))
        .unwrap();
    assert_eq!(candidates.sources[chosen].url, OFFICIAL);
}
#[test]
fn fallback_requires_transport_or_server_failure() {
    let engine = DownloadEngine::default();
    for (error, allowed) in [
        (
            FetchError::Rejected {
                status: 404,
                body: vec![],
            },
            false,
        ),
        (
            FetchError::Rejected {
                status: 403,
                body: vec![],
            },
            false,
        ),
        (
            FetchError::HttpRetryable {
                status: 429,
                retry_after: None,
            },
            false,
        ),
        (
            FetchError::Transport {
                kind: TransportFailure::Timeout(Phase::Connect),
                detail: String::new(),
            },
            true,
        ),
        (
            FetchError::HttpRetryable {
                status: 503,
                retry_after: None,
            },
            true,
        ),
    ] {
        let mut candidates = Candidates::new(job(), true);
        let (chosen, _) = candidates
            .select(&resources(&engine), &NetworkFixture, pair(Tier::Fallback))
            .unwrap();
        assert_eq!(candidates.sources[chosen].url, OFFICIAL);
        candidates.failed(chosen, TransferError::Open(error));
        let next = candidates.select(&resources(&engine), &NetworkFixture, pair(Tier::Fallback));
        assert_eq!(
            next.is_some_and(|(i, _)| candidates.sources[i].url == MIRROR),
            allowed
        );
    }
}

struct Recorder(std::cell::RefCell<Vec<String>>);
impl Network for Recorder {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        std::future::pending().await
    }
    fn download_candidates(&self, _: &[&str], _: bool, _: Option<u64>) -> Vec<DownloadCandidate> {
        pair(Tier::Fallback)
    }
    async fn preconnect(&self, url: &str, _: crate::DownloadProtocol) -> bool {
        self.0.borrow_mut().push(url.to_owned());
        true
    }
}

async fn first_warmups(size: Option<u64>, rate: Option<std::num::NonZeroU64>) -> Vec<String> {
    let engine = DownloadEngine::default();
    engine.set_speed_limit(rate);
    let recorder = Recorder(std::cell::RefCell::default());
    let mut set = Candidates::new(DownloadJob { size, ..job() }, true);
    let r = resources(&engine);
    let w = Arc::default();
    let lane = crate::engine::rescue::LaneFiles::default();
    let mut task = Box::pin(set.run(&r, &recorder, None, &w, &lane));
    assert!(futures::poll!(&mut task).is_pending());
    recorder.0.take()
}

#[tokio::test]
async fn only_the_ready_primary_is_warmed_without_a_speed_cap() {
    assert_eq!(first_warmups(None, None).await, [OFFICIAL]);
    assert!(
        first_warmups(None, std::num::NonZeroU64::new(4096))
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn single_stream_files_do_not_queue_behind_a_speculative_head() {
    assert!(first_warmups(Some(1 << 20), None).await.is_empty());
    assert_eq!(first_warmups(Some((1 << 20) + 1), None).await, [OFFICIAL]);
}

#[test]
fn host_kind_selects_the_profile_independently_of_connection_limits() {
    use crate::{
        DownloadProtocol,
        profile::{LARGE, Profile},
    };
    use axlauncher_network_spi::HostKind;
    let policy = crate::DownloadPolicy::default();
    let profile = |kind, size| {
        Profile::for_job(
            DownloadJob {
                size: Some(size),
                ..job()
            },
            &policy,
            kind,
        )
    };
    let mcim = profile(HostKind::Mcim, LARGE);
    assert_eq!(mcim.parallelism, 2);
    assert_eq!(mcim.min_split, 4 << 20);
    assert!(!mcim.endgame);
    assert!(profile(HostKind::Other, LARGE).endgame);
    assert_eq!(
        profile(HostKind::Other, LARGE - 1).protocol,
        DownloadProtocol::Http1
    );
    assert_eq!(
        profile(HostKind::Mojang, 4 << 20).protocol,
        DownloadProtocol::Http1
    );
    assert_eq!(
        profile(HostKind::Mojang, (4 << 20) - 1).protocol,
        DownloadProtocol::Automatic
    );
}

#[tokio::test]
async fn malformed_sources_fail_before_scheduling_ranges() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let dest = root.path().join("file");
    let request = DownloadJob {
        sources: &["not a URL"],
        size: Some(8 << 20),
        destination: &dest,
        ..job()
    };
    let error = DownloadEngine::default()
        .download(&NetworkFixture, request)
        .await
        .unwrap_err();
    assert!(error.contains("invalid download URL"), "{error}");
}

struct Recovery {
    deadline: tokio::time::Instant,
    recovered: std::cell::Cell<bool>,
}
impl Network for Recovery {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }
    fn download_candidates(&self, _: &[&str], _: bool, _: Option<u64>) -> Vec<DownloadCandidate> {
        let mut items = pair(Tier::Primary);
        if self.recovered.get() {
            return items;
        }
        let left = self
            .deadline
            .saturating_duration_since(tokio::time::Instant::now());
        items[1].gate = if left.is_zero() {
            Gate::Probe
        } else {
            Gate::Open(left)
        };
        items.reverse();
        items
    }
    fn download_estimate(&self, url: &str) -> axlauncher_network_spi::Estimate {
        axlauncher_network_spi::Estimate {
            ttfb: Some(std::time::Duration::from_millis(if url == MIRROR {
                40
            } else {
                200
            })),
            empirical: true,
            ..Default::default()
        }
    }
    fn download_host(&self, _: &str) -> axlauncher_network_spi::DownloadHost {
        axlauncher_network_spi::DownloadHost {
            kind: axlauncher_network_spi::HostKind::Other,
            limit: NonZeroUsize::new(16).unwrap(),
        }
    }
}

#[test]
fn slower_responses_do_not_exclude_a_ready_source_when_the_leader_is_full() {
    let engine = DownloadEngine::default();
    let network = Recovery {
        deadline: tokio::time::Instant::now(),
        recovered: std::cell::Cell::default(),
    };
    let r = resources(&engine);
    let host = r.host("mirror.test", &network, job().purpose);
    let _busy: Vec<_> = (0..16).map(|_| host.try_lease().unwrap()).collect();
    let mut set = Candidates::new(job(), true);
    let (index, _) = set.select(&r, &network, pair(Tier::Primary)).unwrap();
    assert_eq!(set.sources[index].url, OFFICIAL);
}

#[tokio::test(start_paused = true)]
async fn a_missing_replica_does_not_hide_a_temporarily_suspended_pack_source() {
    let engine = DownloadEngine::default();
    let network = Recovery {
        deadline: tokio::time::Instant::now() + std::time::Duration::from_secs(3),
        recovered: std::cell::Cell::default(),
    };
    let r = resources(&engine);
    let mut set = Candidates::new(job(), true);
    let (index, _) = set.select(&r, &network, pair(Tier::Primary)).unwrap();
    assert_eq!(set.sources[index].url, MIRROR);
    set.failed(
        index,
        TransferError::Open(FetchError::Rejected {
            status: 404,
            body: Vec::new(),
        }),
    );
    // The previously ready origin has opened its circuit while the mirror was in flight.
    let result = set.round(&r, &network, None, &Arc::default()).await;
    assert!(matches!(result, Err(DownloadFailure::Unavailable(_))));
}

#[tokio::test(start_paused = true)]
async fn queued_assets_probe_at_expiry_and_spill_to_the_slower_origin() {
    use std::time::Duration;
    let engine = DownloadEngine::default();
    let network = Recovery {
        deadline: tokio::time::Instant::now() + Duration::from_secs(3),
        recovered: std::cell::Cell::default(),
    };
    let host = resources(&engine).host("mirror.test", &network, DownloadPurpose::GameAsset);
    let _busy: Vec<_> = (0..16).map(|_| host.try_lease().unwrap()).collect();
    let jobs = (0..1024).map(async |_| {
        let mut candidates = Candidates::new(
            DownloadJob {
                purpose: DownloadPurpose::GameAsset,
                ..job()
            },
            true,
        );
        let index = candidates
            .ready(&resources(&engine), &network, &mut WaitBudget::default())
            .await
            .unwrap();
        let source = &candidates.sources[index];
        assert_eq!(source.url, OFFICIAL);
        assert!(tokio::time::Instant::now() >= network.deadline);
        assert_eq!(candidates.cold.is_some(), !network.recovered.replace(true));
    });
    tokio::time::timeout(Duration::from_secs(4), futures::future::join_all(jobs))
        .await
        .unwrap();
}
