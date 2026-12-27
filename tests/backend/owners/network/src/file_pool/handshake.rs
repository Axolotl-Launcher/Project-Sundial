// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::ReqwestNetwork;
use axlauncher_network_spi::{DownloadProtocol, FetchError, Network};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

#[tokio::test]
async fn http1_can_connect_before_admission_but_cannot_send_a_request() {
    tokio::time::timeout(Duration::from_secs(10), handshake(DownloadProtocol::Http1))
        .await
        .expect("loopback handshake stalled");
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
    let serve = async {
        let mut reader = BufReader::new(&mut socket);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut headers).await.unwrap(), 0);
        }
        assert!(headers.starts_with("GET /file HTTP/1.1\r\n"));
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
    };
    let (result, ()) = tokio::join!(request, serve);
    result.unwrap();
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
