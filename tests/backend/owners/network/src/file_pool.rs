// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::atomic::AtomicUsize;

fn pool() -> FilePool {
    FilePool::build(Client::builder).unwrap()
}

#[test]
fn requests_rotate_across_every_shard() {
    let pool = pool();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut used = Vec::new();
    for _ in 0..SHARDS * 2 {
        let client = runtime
            .block_on(pool.send("https://example.com/a", async |client: &Client| {
                Ok::<_, FetchError>(format!("{client:p}"))
            }))
            .unwrap();
        used.push(client);
    }

    assert_eq!(used[..SHARDS], used[SHARDS..]);
    used.sort();
    used.dedup();
    assert_eq!(used.len(), SHARDS);
}

#[tokio::test(flavor = "current_thread")]
async fn one_request_per_origin_runs_before_the_connection_is_known() {
    let warmup = Warmup::default();
    let active = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let overlapped = AtomicBool::new(false);
    let request = async || {
        let now = active.fetch_add(1, Ordering::SeqCst) + 1;
        overlapped.fetch_or(
            now > 1 && finished.load(Ordering::SeqCst) == 0,
            Ordering::SeqCst,
        );
        peak.fetch_max(now, Ordering::SeqCst);
        tokio::task::yield_now().await;
        active.fetch_sub(1, Ordering::SeqCst);
        finished.fetch_add(1, Ordering::SeqCst);
        Ok::<_, ()>(())
    };

    let cold = futures::future::join_all((0..4).map(|_| warmup.admit(request()))).await;
    assert!(cold.iter().all(Result::is_ok));
    assert!(!overlapped.load(Ordering::SeqCst));

    peak.store(0, Ordering::SeqCst);
    futures::future::join_all((0..4).map(|_| warmup.admit(request()))).await;
    assert_eq!(peak.load(Ordering::SeqCst), 4);
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_first_request_lets_the_next_request_establish_the_connection() {
    let warmup = Warmup::default();

    assert!(
        warmup
            .admit(async { Err::<(), _>("refused") })
            .await
            .is_err()
    );
    assert!(!warmup.ready.load(Ordering::Acquire));
    assert!(warmup.admit(async { Ok::<_, ()>(()) }).await.is_ok());
    assert!(warmup.ready.load(Ordering::Acquire));
}

#[tokio::test]
async fn preconnect_retries_failures_and_warms_each_protocol_once() {
    use DownloadProtocol::{Automatic, Http1, Http2};
    let files = FileClients::ready(FileTransports {
        resolver: None,
        auto: pool(),
        http1: Client::new(),
        pending_http1: None,
        http2: pool(),
    });
    let origin = "https://example.org";
    let calls = AtomicUsize::new(0);
    let head = async |result| {
        calls.fetch_add(1, Ordering::Relaxed);
        result
    };
    assert!(!files.warm_once(origin, Http1, head(Err(()))).await);
    for protocol in [Http1, Automatic, Http2, Http1, Http2, Automatic] {
        assert!(files.warm_once(origin, protocol, head(Ok(()))).await);
    }
    assert_eq!(calls.load(Ordering::Relaxed), 4);
}

#[tokio::test]
async fn cancellation_releases_the_preconnect_slot() {
    let files = FileClients::ready(FileTransports {
        resolver: None,
        auto: pool(),
        http1: Client::new(),
        pending_http1: None,
        http2: pool(),
    });
    let warm = |request| files.warm_once("https://example.org", DownloadProtocol::Http1, request);
    let pending = std::future::pending::<Result<(), ()>>;
    let mut first = Box::pin(warm(pending()));
    assert!(futures::poll!(&mut first).is_pending());
    assert!(futures::poll!(Box::pin(warm(pending()))).is_ready());
    drop(first);
    assert!(futures::poll!(Box::pin(warm(pending()))).is_pending());
}

async fn successful(pool: &FilePool, url: &str) -> String {
    pool.send(url, async |client| {
        Ok::<_, FetchError>(format!("{client:p}"))
    })
    .await
    .unwrap()
}

async fn reject(pool: &FilePool, url: &str, status: u16) {
    let result = pool
        .send(url, async |_| {
            Err::<(), _>(FetchError::HttpRetryable {
                status,
                retry_after: Some(Duration::from_secs(1)),
            })
        })
        .await;
    assert!(matches!(result, Err(FetchError::HttpRetryable { .. })));
}

#[tokio::test]
async fn a_throttled_origin_reuses_the_only_accepted_connection_across_files() {
    let pool = pool();
    let first = successful(&pool, "https://example.com/a").await;
    reject(&pool, "https://example.com/b", 429).await;
    for _ in 0..SHARDS * 2 {
        assert_eq!(
            successful(&pool.clone(), "https://example.com/c").await,
            first
        );
    }
    let mut other = Vec::new();
    for _ in 0..SHARDS {
        other.push(successful(&pool, "https://example.com:444/d").await);
    }
    other.sort();
    other.dedup();
    assert_eq!(other.len(), SHARDS);
}

#[tokio::test]
async fn throttling_keeps_all_successful_shards_available_for_the_same_origin() {
    let pool = pool();
    let url = "https://example.com/a";
    let mut accepted = Vec::new();
    for _ in 0..3 {
        accepted.push(successful(&pool, url).await);
    }
    reject(&pool, url, 429).await;
    let mut used = Vec::new();
    for _ in 0..6 {
        used.push(successful(&pool, url).await);
    }
    accepted.sort();
    for group in used.chunks_exact_mut(accepted.len()) {
        group.sort();
        assert_eq!(group, accepted);
    }
}

#[test]
fn the_pool_limit_expires_after_the_retry_hint_and_does_not_shorten() {
    let origin = OriginPool::default();
    origin.warmups[2].ready.store(true, Ordering::Release);
    origin.limit(Duration::from_secs(90));
    origin.limit(Duration::ZERO);
    let mut limit = origin.limited.lock().unwrap();
    assert_eq!(limit.unwrap().1, Duration::from_secs(120));
    *limit = Some((Instant::now(), Duration::ZERO));
    drop(limit);
    assert_eq!(origin.index(1, SHARDS), 1);
}

#[tokio::test]
async fn a_rejected_warm_shard_no_longer_attracts_retries() {
    let pool = pool();
    let url = "https://example.com/file";
    let mut clients = Vec::new();
    for _ in 0..SHARDS {
        clients.push(successful(&pool, url).await);
    }
    reject(&pool, url, 429).await;
    for _ in 0..SHARDS {
        assert_ne!(successful(&pool, url).await, clients[0]);
    }
}

#[tokio::test]
async fn other_errors_and_an_empty_warm_set_allow_new_connections() {
    let pool = pool();
    let url = "https://example.com/file";
    reject(&pool, url, 429).await;
    let first = successful(&pool, url).await;
    assert_eq!(successful(&pool, url).await, first);
    let other = "https://example.org/file";
    let normal = successful(&pool, other).await;
    reject(&pool, other, 500).await;
    assert_ne!(successful(&pool, other).await, normal);
}
