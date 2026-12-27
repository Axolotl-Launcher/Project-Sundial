// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::ReqwestNetwork;
use axlauncher_network_spi::{DownloadProtocol, Network};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

#[tokio::test]
async fn http1_can_connect_before_admission_but_cannot_send_a_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    let net = ReqwestNetwork::desktop().unwrap();
    let (release, ready) = oneshot::channel();
    let mut request = std::pin::pin!(net.prepare_http1(
        ready,
        net.open_download(&url, DownloadProtocol::Http1, None),
    ));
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
        let mut method = [0; 4];
        socket.read_exact(&mut method).await.unwrap();
        assert_eq!(&method, b"GET ");
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
    };
    let (result, ()) = tokio::join!(request, serve);
    result.unwrap().unwrap();
}

#[tokio::test]
async fn cancellation_takes_priority_over_a_reusable_connection() {
    let net = ReqwestNetwork::desktop().unwrap();
    let result = net
        .prepare_http1(async { Err(429) }, async {
            panic!("polled a cancelled request")
        })
        .await;
    assert_eq!(result, Err(429));
}
