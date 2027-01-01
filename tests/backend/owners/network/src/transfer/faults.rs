// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::download_http::{Fault, Origin};
use super::*;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn scripts_faults_per_connection() {
    let origin = Origin::start(|id| Fault {
        reset: id == 0,
        retry: (id == 1).then_some(3),
        truncate: id == 2,
        tamper: id == 3,
        ignore_range: id == 3,
        ..Fault::default()
    })
    .await;
    let client = Client::builder().no_proxy().build().unwrap();
    let url = format!("{}/16", origin.url);
    assert!(client.get(&url).send().await.is_err());
    let busy = client.get(&url).send().await.unwrap();
    assert_eq!(busy.status(), 429);
    assert_eq!(busy.headers()[RETRY_AFTER], "3");
    assert!(
        client
            .get(&url)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .is_err()
    );
    let get = || client.get(&url).header(RANGE, "bytes=2-5").send();
    assert_eq!(get().await.unwrap().bytes().await.unwrap()[..], [1; 16]);
    assert_eq!(get().await.unwrap().bytes().await.unwrap()[..], [0; 4]);
    assert_eq!(origin.stats.requests.load(Ordering::Relaxed), 5);
}

#[tokio::test]
async fn delayed_connections_overlap() {
    let delay = Duration::from_millis(10);
    let origin = Origin::start(move |_| Fault {
        latency: delay,
        headers: delay,
        stall: delay,
        rate: 1024,
        ..Fault::default()
    })
    .await;
    let client = Client::builder().no_proxy().build().unwrap();
    let start = std::time::Instant::now();
    let fetch = async || {
        client
            .get(&origin.url)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
    };
    let (a, b) = tokio::join!(fetch(), fetch());
    assert_eq!(a.len() + b.len(), 32);
    assert_eq!(origin.stats.peak.load(Ordering::Relaxed), 2);
    assert!(start.elapsed() >= delay * 3);
}

#[tokio::test]
async fn handshake_errors_retain_the_inner_io_kind() {
    use axlauncher_network_spi::TransportFailure::{Reset, Tls};
    for expected in [Tls, Reset] {
        handshake(expected).await;
    }
}
async fn handshake(expected: axlauncher_network_spi::TransportFailure) {
    use axlauncher_network_spi::TransportFailure::Tls;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}/private", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        assert!(stream.read(&mut [0; 8192]).await.unwrap() > 0);
        if expected == Tls {
            stream.write_all(&[21, 3, 3, 0, 2, 2, 40]).await.unwrap();
        } else {
            stream.set_zero_linger().unwrap();
        }
    });
    let client = Client::builder().no_proxy().build().unwrap();
    let error = client.get(url).send().await.unwrap_err();
    use std::error::Error as _;
    let mut root = error.source().unwrap();
    while let Some(inner) = root.source() {
        root = inner;
    }
    let cause = root.to_string();
    let failure = FetchError::from(request_error(error, Phase::Response));
    assert!(failure.to_string().contains(&cause), "{failure}");
    assert!(
        matches!(failure,FetchError::Transport{kind,..} if kind==expected),
        "{failure:?}"
    );
    assert!(failure.is_retryable());
    assert!(!failure.to_string().contains("private"));
    server.await.unwrap();
}

#[tokio::test]
async fn repeated_truncated_bodies_trip_the_submitted_origin() {
    check_truncation(true).await;
    check_truncation(false).await;
}

async fn check_truncation(streaming: bool) {
    use axlauncher_network_spi::{Gate, Network};
    let origin = Origin::start(|_| Fault {
        truncate: true,
        ..Fault::default()
    })
    .await;
    let url = format!("{}/16", origin.url);
    let net = crate::ReqwestNetwork::new(Client::builder().no_proxy().build().unwrap());
    for _ in 0..5 {
        if streaming {
            assert_truncated_file(&net, &url).await;
        } else {
            assert!(matches!(
                net.fetch(&url).await,
                Err(FetchError::Transport { .. })
            ));
        }
        assert_eq!(net.health.snapshot(&url).failure_rate, 1.0);
    }
    assert!(matches!(net.health.snapshot(&url).gate, Gate::Open(_)));
}

async fn assert_truncated_file(net: &crate::ReqwestNetwork, url: &str) {
    use axlauncher_network_spi::Network;
    let mut body = net
        .open_download(url, DownloadProtocol::Automatic, None)
        .await
        .unwrap()
        .body;
    loop {
        match body.next_chunk().await {
            Ok(Some(_)) => continue,
            Err(FetchError::Transport { .. }) => break,
            other => panic!("unexpected body result {other:?}"),
        }
    }
}

#[tokio::test]
async fn one_http2_disconnect_needs_an_independent_asset_probe() {
    use axlauncher_network_spi::Gate;
    const ASSET: &str = "https://resources.download.minecraft.net/ab/item";
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/item", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || http2::disconnect_multiplexed(listener, 8));
    let transport = ReqwestNetwork::new(
        Client::builder()
            .no_proxy()
            .http2_prior_knowledge()
            .build()
            .unwrap(),
    );
    let routes = ReqwestNetwork::desktop().unwrap();
    let open = || {
        routes.open_tracked(
            ASSET,
            None,
            transport.open_download(&address, DownloadProtocol::Http2, None),
        )
    };
    let mut warm = open().await.unwrap().body;
    while warm.next_chunk().await.unwrap().is_some() {}
    let requests = (0..8).map(|_| open());
    let results = futures::future::join_all(requests).await;
    server.join().unwrap();
    assert!(
        results
            .iter()
            .all(|r| matches!(r, Err(FetchError::Transport { .. })))
    );
    assert_eq!(routes.health.snapshot(ASSET).gate, Gate::Probe);
    let probe = routes.health.admit(ASSET, false).unwrap();
    probe.record(Duration::from_millis(40), None);
    assert_eq!(routes.health.snapshot(ASSET).gate, Gate::Ready);
}
