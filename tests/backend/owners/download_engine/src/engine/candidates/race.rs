// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_network_spi::Estimate;
use std::cell::RefCell;
use std::time::Duration;

const REFUSED: &str = "https://refused.test/file";

#[derive(Default)]
struct Race {
    warmed: RefCell<Vec<String>>,
    fetched: RefCell<Vec<String>>,
    stalled: bool,
    measured: bool,
    open_after_warmup: bool,
}

impl Network for Race {
    async fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.fetched.borrow_mut().push(url.to_owned());
        Ok(b"abc".to_vec())
    }

    fn download_candidates(&self, _: &[&str], _: bool, _: Option<u64>) -> Vec<DownloadCandidate> {
        let mut candidates = pair(Tier::Primary);
        candidates.reverse();
        if self.open_after_warmup && !self.warmed.borrow().is_empty() {
            candidates[1].gate = Gate::Open(Duration::from_secs(15));
        }
        let mut open = DownloadCandidate::from("https://open.test/file");
        open.gate = Gate::Open(Duration::from_secs(5));
        let mut fallback = DownloadCandidate::from("https://fallback.test/file");
        fallback.tier = Tier::Fallback;
        candidates.extend([
            DownloadCandidate::from("https://official.test:443/second-path"),
            DownloadCandidate::from(REFUSED),
            open,
            fallback,
        ]);
        candidates
    }

    async fn preconnect(&self, url: &str, _: crate::DownloadProtocol) -> bool {
        self.warmed.borrow_mut().push(url.to_owned());
        match url {
            REFUSED => false,
            MIRROR if !self.stalled => {
                tokio::task::yield_now().await;
                true
            }
            OFFICIAL | MIRROR => std::future::pending().await,
            _ => unreachable!("ineligible origin or duplicate warmup"),
        }
    }

    fn download_estimate(&self, url: &str) -> Estimate {
        Estimate {
            bytes_per_second: (url == OFFICIAL && self.measured).then_some(25. * 1048576.),
            ..Estimate::default()
        }
    }
}

async fn download(engine: &DownloadEngine, network: &Race) {
    let root = crate::test_tempfile::tempdir().unwrap();
    let dest = root.path().join("verified");
    let file = DownloadJob {
        size: Some(3),
        sha1: Some("a9993e364706816aba3e25717850c26c9cd0d89d"),
        destination: &dest,
        ..job()
    };
    engine.download(network, file).await.unwrap();
    assert_eq!(engine.stats().active_connections, 0);
    assert_eq!(engine.stats().bytes_received, 3);
    assert_eq!(std::fs::read(dest).unwrap(), b"abc");
}

#[tokio::test]
async fn only_the_first_successful_connection_fetches_the_file() {
    let network = Race::default();
    download(&DownloadEngine::default(), &network).await;
    assert_eq!(network.warmed.take(), [OFFICIAL, MIRROR, REFUSED]);
    assert_eq!(network.fetched.take(), [MIRROR]);
}

#[tokio::test]
async fn a_circuit_opened_during_the_race_disqualifies_the_winner() {
    let network = Race {
        open_after_warmup: true,
        ..Race::default()
    };
    download(&DownloadEngine::default(), &network).await;
    assert!(network.warmed.borrow().iter().any(|u| u == MIRROR));
    assert_eq!(network.fetched.take(), [OFFICIAL]);
}

#[tokio::test]
async fn speed_caps_and_measured_throughput_preserve_normal_selection() {
    for (measured, rate) in [(true, None), (false, std::num::NonZeroU64::new(4096))] {
        let engine = DownloadEngine::default();
        engine.set_speed_limit(rate);
        let network = Race {
            measured,
            ..Race::default()
        };
        download(&engine, &network).await;
        assert_eq!(network.fetched.take(), [OFFICIAL]);
        assert!(
            network
                .warmed
                .borrow()
                .iter()
                .all(|url| measured && url == OFFICIAL)
        );
    }
}

#[tokio::test(start_paused = true)]
async fn stalled_connections_fall_back_to_order_and_cancellation_releases_leases() {
    let engine = DownloadEngine::default();
    let network = Race {
        stalled: true,
        ..Race::default()
    };
    let r = resources(&engine);
    let mut candidates = Candidates::new(job(), true);
    let mut pending = Box::pin(candidates.initial_order(&r, &network));
    assert!(futures::poll!(&mut pending).is_pending());
    assert_eq!(engine.stats().active_connections, 2);
    drop(pending);
    assert_eq!(engine.stats().active_connections, 0);
    let start = tokio::time::Instant::now();
    candidates.initial_order(&r, &network).await;
    let selected = candidates
        .ready(&r, &network, &mut WaitBudget::default())
        .await
        .unwrap();
    assert_eq!(candidates.sources[selected].url, OFFICIAL);
    assert_eq!(start.elapsed(), Duration::from_secs(2));
    assert_eq!(engine.stats().active_connections, 0);
}
