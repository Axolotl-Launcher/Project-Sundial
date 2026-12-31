// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use futures::stream;
use std::future::ready;
use std::sync::atomic::{AtomicUsize, Ordering};

fn answer(ips: &[&str]) -> Answer {
    Answer {
        addresses: ips
            .iter()
            .map(|ip| SocketAddr::new(ip.parse().unwrap(), 0))
            .collect(),
        ttl: 30,
    }
}

#[tokio::test]
async fn all_unique_system_and_doh_addresses_can_win() {
    let replies = [
        Some(answer(&["198.18.0.7", "fdfe:dcba:9876::7"])),
        Some(answer(&["192.0.2.1", "192.0.2.2"])),
        None,
        Some(answer(&["192.0.2.2", "192.0.2.3"])),
        Some(answer(&["2001:db8::1"])),
    ];
    let addresses = collect(stream::iter(replies)).await.unwrap().addresses;
    assert_eq!(addresses.len(), 6);
    for (index, address) in addresses.iter().enumerate() {
        let winner = race(&addresses, |ip| ready((ip == address.ip()).then_some(()))).await;
        assert_eq!(winner, Some(index));
    }
}

#[tokio::test]
async fn stalled_and_failed_handshakes_cannot_block_a_valid_peer() {
    let addresses = answer(&["192.0.2.1", "2001:db8::1", "198.18.0.7"]).addresses;
    let stalled = addresses[0].ip();
    let valid = addresses[2].ip();
    let winner = race(&addresses, |ip| handshake(ip, stalled, valid));
    assert_eq!(
        timeout(Duration::from_secs(1), winner).await.unwrap(),
        Some(2)
    );
    assert!(race(&addresses, |_| ready(None)).await.is_none());
}

async fn handshake(ip: IpAddr, stalled: IpAddr, valid: IpAddr) -> Option<()> {
    if ip == stalled {
        return std::future::pending().await;
    }
    (ip == valid).then_some(())
}

#[tokio::test]
async fn concurrent_downloads_share_one_race_and_refresh_expired_routes() {
    let slot = Slot::default();
    let calls = AtomicUsize::new(0);
    let lookup = || async {
        calls.fetch_add(1, Ordering::Relaxed);
        tokio::task::yield_now().await;
        Ok(Routes::new(answer(&["192.0.2.1"])))
    };
    let results = futures::future::join_all((0..16).map(|_| cached_routes(&slot, lookup()))).await;
    assert!(results.iter().all(Result::is_ok));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    drop(results);
    let mut expired = Routes::new(answer(&["192.0.2.2"]));
    expired.expires = Instant::now();
    *slot.lock().await = Some(Arc::new(expired));
    let refreshed = cached_routes(&slot, lookup()).await.unwrap();
    assert_eq!(refreshed.ordered(), answer(&["192.0.2.1"]).addresses);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn cancellation_and_empty_answers_leave_the_next_attempt_free_to_retry() {
    let slot = Slot::default();
    let mut waiting = Box::pin(cached_routes(&slot, std::future::pending()));
    assert!(futures::poll!(&mut waiting).is_pending());
    drop(waiting);
    let empty = collect(stream::iter([None, Some(answer(&[]))])).await;
    assert!(empty.is_none());
    let failed = cached_routes(&slot, async { Err(std::io::ErrorKind::NotFound.into()) }).await;
    assert!(failed.is_err());
    assert!(slot.try_lock().unwrap().is_none());
}

#[tokio::test]
async fn download_racing_is_scoped_to_content_and_respects_system_suffixes() {
    let mut config = super::super::DohConfig::default();
    config.system_suffixes.push("forgecdn.net".into());
    let files = FileResolver::new(Arc::new(DohResolver::new(config).unwrap()));
    for name in [
        "api.curseforge.com",
        "edge.forgecdn.net",
        "cdn.modrinth.com.example",
    ] {
        drop(files.resolve(name.parse().unwrap()));
    }
    assert!(files.hosts.lock().unwrap().is_empty());
    let host = "cdn.modrinth.com";
    let expected = answer(&["198.18.0.7", "192.0.2.7"]);
    let slot = files.slot(host);
    *slot.lock().await = Some(Arc::new(Routes::new(expected.clone())));
    let addresses = files.resolve(host.parse().unwrap()).await.unwrap();
    assert_eq!(addresses.collect::<Vec<_>>(), expected.addresses);
}

#[test]
fn a_burst_can_sample_one_alternative_before_the_first_body_arrives() {
    let routes = Routes::new(answer(&["192.0.2.1", "198.18.0.7", "2001:db8::1"]));
    let first = routes.addresses[0];
    let alternatives = (0..16)
        .map(|_| routes.ordered()[0])
        .filter(|peer| *peer != first);
    assert_eq!(alternatives.count(), 1);
}

#[test]
fn sustained_body_throughput_can_replace_the_handshake_winner() {
    let routes = Arc::new(Routes::new(answer(&["192.0.2.1", "198.18.0.7"])));
    let early = routes.addresses[0];
    let fast = routes.addresses[1];
    assert_eq!(routes.ordered()[0], early);
    let chunk = Ok(Some(Bytes::from(vec![1; 512 * 1024])));
    let mut first = routes.sample(early.ip()).unwrap();
    first.started -= Duration::from_secs(2);
    first.observe(&chunk);
    assert_eq!(routes.ordered()[0], fast);
    assert_eq!(routes.ordered()[0], early);
    let mut other = routes.sample(fast.ip()).unwrap();
    other.started -= Duration::from_millis(250);
    other.observe(&chunk);
    assert_eq!(routes.ordered()[0], fast);
    other.observe(&Err(FetchError::Retryable(String::from(
        "connection reset",
    ))));
    assert_eq!(routes.ordered()[0], early);
}

#[test]
fn proxies_and_tiny_responses_do_not_change_the_ranking() {
    let routes = Arc::new(Routes::new(answer(&["192.0.2.1", "198.18.0.7"])));
    assert!(routes.sample("127.0.0.1".parse().unwrap()).is_none());
    let mut sample = routes.sample(routes.addresses[1].ip()).unwrap();
    sample.started -= Duration::from_secs(1);
    sample.observe(&Ok(Some(Bytes::from_static(b"x"))));
    sample.observe(&Ok(None));
    assert_eq!(routes.ordered(), routes.addresses);
    assert!(routes.history.lock().unwrap().rates.is_empty());
}
