// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::retry_tests::{PRIMARY, job, paused, whole};
use crate::{DownloadEngine, DownloadProtocol};
use axlauncher_network_spi::{
    DownloadBody, DownloadObservation, DownloadResponse, FetchError, Network, RangeRequest,
};
use std::cell::Cell;
use std::time::Duration;

#[derive(Default)]
struct Queued {
    attempts: Cell<usize>,
    timeouts: Cell<usize>,
}

impl Network for Queued {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }

    async fn open_attempt<E: From<FetchError>>(
        &self,
        _: &str,
        _: DownloadProtocol,
        _: Option<RangeRequest<'_>>,
        generation: &std::sync::OnceLock<u64>,
        admission: impl Future<Output = Result<(), E>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, E> {
        self.attempts.set(self.attempts.get() + 1);
        generation.get_or_init(|| 7);
        tokio::time::sleep(Duration::from_secs(12)).await;
        admission.await?;
        tokio::time::sleep(Duration::from_millis(50)).await;
        Ok(whole(vec![7; 1024], false))
    }

    fn observe_download(&self, _: &str, observation: DownloadObservation) {
        if matches!(observation, DownloadObservation::AttemptTimeout(7)) {
            self.timeouts.set(self.timeouts.get() + 1);
        }
    }
}

async fn delayed_send(buffered: bool) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("tiny");
    let engine = DownloadEngine::default();
    let net = Queued::default();
    let hash = sha1_smol::Sha1::from([7; 1024]).digest().to_string();
    let mut request = job(&dest, &[PRIMARY], 1024);
    if buffered {
        request.sha1 = Some(&hash);
    }
    let result =
        tokio::time::timeout(Duration::from_secs(20), engine.download(&net, request)).await;
    assert_eq!(net.timeouts.get(), 0);
    assert_eq!(net.attempts.get(), 1);
    result.unwrap().unwrap();
    assert_eq!(std::fs::read(dest).unwrap(), [7; 1024]);
}

#[test]
fn send_slot_deadline_excludes_queue_time_for_whole_files() {
    paused(delayed_send(false));
}

#[test]
fn send_slot_deadline_excludes_queue_time_for_buffered_files() {
    paused(delayed_send(true));
}
