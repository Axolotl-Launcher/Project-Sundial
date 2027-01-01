// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{MirrorHosts, MirrorSettings};
use axlauncher_network_spi::{DownloadObservation, FetchError};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::test]
async fn mcim_cannot_redirect_to_an_open_official_origin() {
    let official = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mirror = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = mirror.local_addr().unwrap();
    let target = "https://cdn.modrinth.com/data/a".to_owned();
    let health = Arc::new(Book::default());
    for _ in 0..2 {
        health.observe(&target, DownloadObservation::IntegrityMismatch);
    }
    let policy = Policy {
        health: health.clone(),
        allow: Some(|u| u.scheme() == "https" && u.host_str() == Some("cdn.modrinth.com")),
        mirrors: Arc::new(Mirrors::new(MirrorSettings {
            hosts: MirrorHosts {
                mcim: Some("mcim.test".parse().unwrap()),
                ..Default::default()
            },
            ..Default::default()
        })),
    };
    let client = reqwest::Client::builder()
        .no_proxy()
        .resolve("mcim.test", address)
        .resolve("cdn.modrinth.com", official.local_addr().unwrap())
        .redirect(policy.redirects())
        .build()
        .unwrap();
    let reply = format!("HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\n\r\n");
    let service = tokio::spawn(async move {
        let (mut stream, _) = mirror.accept().await.unwrap();
        assert!(stream.read(&mut [0; 1024]).await.unwrap() > 0);
        stream.write_all(reply.as_bytes()).await.unwrap();
    });
    tokio::select! {
        sent=client.get(format!("http://mcim.test:{}/data/a",address.port())).send()=>{
            let error=sent.unwrap_err();assert!(error.is_redirect());
            assert!(matches!(FetchError::from(crate::transfer::request_error(error,axlauncher_network_spi::Phase::Response)),FetchError::Fatal(_)));
        }
        _=official.accept()=>panic!("contacted open official CDN"),
    }
    service.await.unwrap();
    assert_eq!(health.snapshot(&target).failure_rate, 0.0);
    assert!(matches!(health.snapshot(&target).gate, Gate::Open(_)));
}
