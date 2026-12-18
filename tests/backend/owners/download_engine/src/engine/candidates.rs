// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::DownloadEngine;
fn resources(engine: &DownloadEngine) -> SourceResources<'_> {
    SourceResources::new(
        &engine.policy,
        &engine.resources,
        &engine.hosts,
        &engine.connection_shares,
        engine.storage.get(),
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
    fn download_connection_limit(&self, _: &str) -> NonZeroUsize {
        NonZeroUsize::MIN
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
    async fn preconnect(&self, url: &str, _: crate::DownloadProtocol) {
        self.0.borrow_mut().push(url.to_owned());
    }
}
#[tokio::test]
async fn only_the_ready_primary_is_warmed_without_a_speed_cap() {
    let engine = DownloadEngine::default();
    let recorder = Recorder(std::cell::RefCell::default());
    for rate in [None, std::num::NonZeroU64::new(4096)] {
        engine.set_speed_limit(rate);
        let mut set = Candidates::new(job(), true);
        let r = resources(&engine);
        let w = Arc::default();
        let lane = crate::engine::rescue::LaneFiles::default();
        let mut task = Box::pin(set.run(&r, &recorder, None, &w, &lane));
        assert!(futures::poll!(&mut task).is_pending());
    }
    assert_eq!(recorder.0.take(), [OFFICIAL]);
}
