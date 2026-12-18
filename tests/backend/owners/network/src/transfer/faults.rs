// SPDX-FileCopyrightText: 2026 Axolotl Team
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
