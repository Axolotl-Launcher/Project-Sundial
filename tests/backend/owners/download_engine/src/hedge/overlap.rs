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
