// SPDX-FileCopyrightText: 2026 Axolotl Team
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
    assert_eq!(std::fs::read(dest).unwrap(), bytes);
    assert_eq!(engine.stats().active_connections, 0);
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}
