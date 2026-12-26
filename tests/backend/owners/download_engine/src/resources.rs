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
    let mut pending = std::pin::pin!(host.acquire_capped(|| ceiling.get()));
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
