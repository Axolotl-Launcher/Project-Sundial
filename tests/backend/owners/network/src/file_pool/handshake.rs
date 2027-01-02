// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::ReqwestNetwork;
use axlauncher_network_spi::{DownloadProtocol, FetchError, Network};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

#[tokio::test]
async fn a_cold_connection_can_handshake_but_cannot_send_before_admission() {
    for protocol in [DownloadProtocol::Http1, DownloadProtocol::Automatic] {
        tokio::time::timeout(Duration::from_secs(10), handshake(protocol, false))
            .await
            .expect("loopback handshake stalled");
    }
}

#[tokio::test]
async fn a_connected_socket_can_wait_longer_than_both_network_deadlines() {
    handshake(DownloadProtocol::Http1, true).await;
}

async fn handshake(protocol: DownloadProtocol, delay: bool) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    let net = ReqwestNetwork::desktop().unwrap();
    let (release, ready) = oneshot::channel();
    let admission = async {
        ready.await.unwrap();
        Ok::<_, FetchError>(())
    };
    let generation = std::sync::OnceLock::new();
    let mut request =
        std::pin::pin!(net.open_attempt(&url, protocol, None, &generation, admission));
    let (mut socket, _) = tokio::select! {
        result = listener.accept() => result.unwrap(),
        _ = &mut request => panic!("request completed before connecting"),
    };
    assert!(futures::poll!(&mut request).is_pending());
    assert_eq!(
        socket.try_read(&mut [0]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    if delay {
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(30)).await;
        assert!(futures::poll!(&mut request).is_pending());
        tokio::time::resume();
    }
    release.send(()).unwrap();
    let (result, ()) = tokio::join!(request, respond(&mut socket));
    result.unwrap();
}

async fn read_get(socket: &mut tokio::net::TcpStream) {
    let mut reader = BufReader::new(&mut *socket);
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        assert_ne!(reader.read_line(&mut headers).await.unwrap(), 0);
    }
    assert!(headers.starts_with("GET /file HTTP/1.1\r\n"));
}

async fn respond(socket: &mut tokio::net::TcpStream) {
    read_get(socket).await;
    socket
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
        .await
        .unwrap();
}

#[tokio::test]
async fn cancellation_takes_priority_over_a_reusable_connection() {
    let net = ReqwestNetwork::desktop().unwrap();
    let result: Result<(), FetchError> = net
        .files
        .prepare(
            async { Err(FetchError::Retryable("cancelled".into())) },
            async { panic!("polled a cancelled request") },
        )
        .await;
    assert!(matches!(result, Err(FetchError::Retryable(_))));
}

#[tokio::test]
async fn an_idle_socket_cannot_bypass_a_pending_send_slot() {
    tokio::time::timeout(Duration::from_secs(10), idle_socket())
        .await
        .expect("loopback request stalled");
}

async fn idle_socket() {
    use axlauncher_network_spi::DownloadBody;
    use tokio::io::AsyncReadExt;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    let net = ReqwestNetwork::desktop().unwrap();
    let first = async {
        let mut response = net
            .open_download(&url, DownloadProtocol::Http1, None)
            .await
            .unwrap();
        assert!(response.body.next_chunk().await.unwrap().is_none());
    };
    let serve = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        respond(&mut socket).await;
        socket
    };
    let ((), mut idle) = tokio::join!(first, serve);
    let (cancel, pending) = oneshot::channel();
    let generation = std::sync::OnceLock::new();
    let mut request =
        std::pin::pin!(
            net.open_attempt(&url, DownloadProtocol::Http1, None, &generation, async {
                pending.await.unwrap();
                Err::<(), _>(FetchError::Retryable("cancelled".to_owned()))
            })
        );
    let (mut new, _) = tokio::select! {
        result = listener.accept() => result.unwrap(),
        Ok(_) = idle.read_u8() => panic!("idle socket sent a request without admission"),
        _ = &mut request => panic!("request completed without admission"),
    };
    cancel.send(()).unwrap();
    assert!(matches!(request.await, Err(FetchError::Retryable(_))));
    match new.read(&mut [0]).await {
        Ok(0) => {}
        Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
        other => panic!("expected a closed connection without request bytes, got {other:?}"),
    }
}

#[tokio::test]
async fn a_new_stream_on_a_warm_shard_waits_for_admission() {
    check_reuse(false).await;
}

#[tokio::test]
async fn a_throttled_shard_cannot_reuse_its_connection_before_admission() {
    check_reuse(true).await;
}

async fn check_reuse(rejected: bool) {
    use reqwest::Client;
    let net = ReqwestNetwork::desktop().unwrap();
    let pool = &net.files.get().unwrap().http2;
    let url = "https://files.invalid/file";
    for _ in 0..super::super::SHARDS {
        let reply = if rejected {
            Err(FetchError::HttpRetryable {
                status: 429,
                retry_after: None,
            })
        } else {
            Ok(())
        };
        let result = pool.send(url, async move |_: &Client| reply).await;
        assert_eq!(result.is_err(), rejected);
    }
    assert_gated(&net, pool, url).await;
}

#[tokio::test]
async fn a_redirect_cannot_warm_an_ungated_connection_for_another_origin() {
    tokio::time::timeout(Duration::from_secs(10), redirected_pool())
        .await
        .expect("redirect stalled");
}

async fn redirected_pool() {
    let first = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let second = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let source = format!("http://{}/file", first.local_addr().unwrap());
    let target = format!("http://{}/file", second.local_addr().unwrap());
    let net = ReqwestNetwork::desktop().unwrap();
    let pool = &net.files.get().unwrap().auto;
    let redirected = pool.send(&source, async |client: &reqwest::Client| {
        let response = client.get(&source).send().await.unwrap();
        assert_eq!(response.url().as_str(), target);
        assert!(response.bytes().await.unwrap().is_empty());
        Ok(())
    });
    let serve = async {
        let (mut socket, _) = first.accept().await.unwrap();
        read_get(&mut socket).await;
        let redirect =
            format!("HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\n\r\n");
        socket.write_all(redirect.as_bytes()).await.unwrap();
        let (mut idle, _) = second.accept().await.unwrap();
        respond(&mut idle).await;
        idle
    };
    let (result, _idle) = tokio::join!(redirected, serve);
    result.unwrap();
    assert_gated(&net, pool, &target).await;
}

async fn assert_gated(net: &ReqwestNetwork, pool: &super::super::FilePool, url: &str) {
    use reqwest::Client;
    let (release, ready) = oneshot::channel();
    let sent = std::cell::Cell::new(false);
    let admission = async {
        ready.await.unwrap();
        Ok::<_, FetchError>(())
    };
    let stream = pool.send(url, async |_: &Client| {
        sent.set(true);
        Ok(())
    });
    let mut request = std::pin::pin!(net.files.prepare(admission, stream));
    assert!(futures::poll!(&mut request).is_pending());
    assert!(!sent.get());
    release.send(()).unwrap();
    request.await.unwrap();
    assert!(sent.get());
}

#[tokio::test(start_paused = true)]
async fn only_sent_requests_time_out_waiting_for_headers() {
    let net = ReqwestNetwork::desktop().unwrap();
    let url = "https://queued.invalid/file";
    let (release, ready) = oneshot::channel();
    let stream = net.open_tracked(
        url,
        None,
        std::future::pending::<
            Result<axlauncher_network_spi::DownloadResponse<Option<bytes::Bytes>>, FetchError>,
        >(),
    );
    let admission = async {
        ready.await.unwrap();
        Ok::<_, FetchError>(())
    };
    let mut request = std::pin::pin!(net.files.prepare(admission, stream));
    assert!(futures::poll!(&mut request).is_pending());
    tokio::time::advance(Duration::from_secs(30)).await;
    assert!(futures::poll!(&mut request).is_pending());
    release.send(()).unwrap();
    assert!(futures::poll!(&mut request).is_pending());
    tokio::time::advance(Duration::from_secs(21)).await;
    assert!(matches!(
        futures::poll!(&mut request),
        std::task::Poll::Ready(Err(FetchError::Transport {
            kind: axlauncher_network_spi::TransportFailure::Timeout(
                axlauncher_network_spi::Phase::Response
            ),
            ..
        }))
    ));
}
