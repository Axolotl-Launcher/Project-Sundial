// SPDX-FileCopyrightText: 2026 Axolotl Team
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
        tokio::time::timeout(Duration::from_secs(10), handshake(protocol))
            .await
            .expect("loopback handshake stalled");
    }
}

async fn handshake(protocol: DownloadProtocol) {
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
    release.send(()).unwrap();
    let (result, ()) = tokio::join!(request, respond(&mut socket));
    result.unwrap();
}

async fn respond(socket: &mut tokio::net::TcpStream) {
    let mut reader = BufReader::new(&mut *socket);
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        assert_ne!(reader.read_line(&mut headers).await.unwrap(), 0);
    }
    assert!(headers.starts_with("GET /file HTTP/1.1\r\n"));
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
    use reqwest::Client;
    let net = ReqwestNetwork::desktop().unwrap();
    let pool = &net.files.get().unwrap().http2;
    let url = "https://files.invalid/file";
    for _ in 0..super::super::SHARDS {
        pool.send(url, async |_: &Client| Ok(())).await.unwrap();
    }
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
