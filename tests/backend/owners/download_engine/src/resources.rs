// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::num::NonZeroU64;
use std::time::Duration;

use super::Bandwidth;

#[test]
fn simultaneous_reads_share_one_bandwidth_budget() {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(async {
            let rate = NonZeroU64::new(32 * 1024).unwrap();
            let started = tokio::time::Instant::now();
            let bandwidth = Bandwidth::new(Some(rate));

            futures::join!(bandwidth.acquire(4096), bandwidth.acquire(4096));

            assert!(started.elapsed() >= Duration::from_millis(250));
        });
}

#[test]
fn host_admission_shares_usage_but_respects_each_purpose_limit() {
    let hosts = super::Quotas::default();
    let narrow = hosts.for_key("official", std::num::NonZeroUsize::MIN);
    let wide = hosts.for_key("official", std::num::NonZeroUsize::new(2).unwrap());
    let first = wide.try_lease().unwrap();
    assert!(narrow.full());
    let second = wide.try_lease().unwrap();
    assert!(wide.full());
    drop((first, second));
    assert!(!narrow.full());
}

#[tokio::test]
async fn already_queued_requests_observe_a_new_origin_limit() {
    let host = super::Quota::new(std::num::NonZeroUsize::new(2).unwrap());
    let first = host.acquire().await;
    let second = host.acquire().await;
    let ceiling = std::cell::Cell::new(2);
    let mut pending =
        std::pin::pin!(host.acquire_capped(|| Some((ceiling.get(), Duration::from_secs(30)))));
    assert!(futures::poll!(&mut pending).is_pending());
    ceiling.set(1);
    drop(first);
    assert!(futures::poll!(&mut pending).is_pending());
    drop(second);
    let admitted = pending.await;
    assert_eq!(host.active(), 1);
    drop(admitted);
    assert_eq!(host.active(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_queued_request_wakes_when_the_origin_limit_expires() {
    check_origin_expiry(false).await;
}

#[tokio::test(start_paused = true)]
async fn a_queued_request_rechecks_an_extended_origin_limit() {
    check_origin_expiry(true).await;
}

async fn check_origin_expiry(extend: bool) {
    use crate::retry::{Attempts, Cooldowns};
    use axlauncher_network_spi::FetchError;
    use std::sync::Arc;

    let host = super::Quota::new(std::num::NonZeroUsize::new(4).unwrap());
    let long_response = host.acquire().await;
    let limits = Arc::new(Cooldowns::default());
    let origin = url::Url::parse("https://files.invalid/a").unwrap().origin();
    let throttle = FetchError::HttpRetryable {
        status: 429,
        retry_after: Some(Duration::from_secs(1)),
    };
    let attempts = Attempts::default();
    limits.observe(&origin, &throttle, &attempts, 2, None);
    tokio::time::advance(Duration::from_secs(1)).await;

    // Run independently so polling the test timeout cannot wake the waiter.
    let waiter = tokio::spawn({
        let (host, limits, origin) = (host.clone(), limits.clone(), origin.clone());
        async move {
            host.acquire_capped(|| limits.cap_with_expiry(&origin))
                .await
        }
    });
    tokio::task::yield_now().await;
    if extend {
        tokio::time::advance(Duration::from_secs(10)).await;
        limits.observe(&origin, &throttle, &attempts, 1, None);
    }
    let start = tokio::time::Instant::now();
    let expected = Duration::from_secs(if extend { 31 } else { 30 });
    let admitted = tokio::time::timeout(expected + Duration::from_secs(1), waiter)
        .await
        .expect("the host still has free slots after the cap expires")
        .unwrap();
    assert!(start.elapsed() >= expected);
    assert_eq!(host.active(), 2);
    drop((admitted, long_response));
    assert_eq!(host.active(), 0);
}
