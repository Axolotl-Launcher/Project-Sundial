// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Origins, Slot};
use futures::{FutureExt, poll};
use url::Url;

#[tokio::test]
async fn each_wave_needs_successful_responses_before_another_can_start() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let other = Url::parse("https://files.invalid:8443/b").unwrap().origin();
    let mut slots = Vec::new();
    for width in [5, 6, 9] {
        fill(&origins, &origin, &mut slots, width).await;
        assert!(poll!(std::pin::pin!(origins.admit(&origin, None, false))).is_pending());
        assert!(poll!(std::pin::pin!(origins.admit(&other, None, false))).is_ready());
        slots.last().unwrap().received(usize::MAX);
    }
}

async fn fill(origins: &Origins, origin: &url::Origin, slots: &mut Vec<Slot>, width: usize) {
    let start = slots.len();
    for _ in start..width {
        slots.push(origins.admit(origin, None, false).await);
    }
    for slot in &slots[start..width - 1] {
        slot.received(usize::MAX);
    }
}

#[test]
fn late_headers_never_open_an_unbounded_group() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let admit = || origins.admit(&origin, None, false).now_or_never();
    let mut slots = Vec::new();
    for confirmed in 0..65 {
        while let Some(slot) = admit() {
            slots.push(slot);
            assert!(slots.len() <= (confirmed + 4).max(5));
        }
        assert!(slots.len() > confirmed);
        if [4, 5, 8, 16, 32, 64].contains(&confirmed) {
            assert_eq!(slots.len(), confirmed + 1);
        }
        slots[confirmed].received(usize::MAX);
    }
}

#[tokio::test]
async fn short_objects_can_grow_the_window_but_cancelled_requests_cannot() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let mut held = Vec::new();
    for _ in 0..4 {
        held.push(origins.admit(&origin, None, false).await);
    }
    for _ in 0..12 {
        drop(origins.admit(&origin, None, false).await);
    }
    for _ in 0..5 {
        let slot = origins.admit(&origin, None, false).await;
        assert!(poll!(std::pin::pin!(origins.admit(&origin, None, false))).is_pending());
        slot.received(usize::MAX);
    }
    for _ in 0..5 {
        held.push(origins.admit(&origin, None, false).await);
    }
    drop(held);
    let mut fresh = Vec::new();
    for _ in 0..5 {
        fresh.push(origins.admit(&origin, None, false).await);
    }
    assert!(poll!(std::pin::pin!(origins.admit(&origin, None, false))).is_pending());
}

#[tokio::test]
async fn short_files_share_the_first_group_with_long_files_on_the_same_origin() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/small").unwrap().origin();
    let mut held = Vec::new();
    for _ in 0..9 {
        held.push(origins.admit(&origin, Some(65536), false).await);
    }
    let large = origins.admit(&origin, Some(64 * 1024 * 1024), false);
    assert!(poll!(std::pin::pin!(large)).is_pending());
    let small = origins.admit(&origin, Some(65536), false);
    assert!(poll!(std::pin::pin!(small)).is_pending());
}

#[tokio::test]
async fn a_four_mib_file_probes_before_admitting_more_than_five_requests() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/medium").unwrap().origin();
    let mut held = Vec::new();
    for _ in 0..5 {
        held.push(origins.admit(&origin, Some(4 << 20), false).await);
    }
    let sixth = origins.admit(&origin, Some(4 << 20), false);
    let mut sixth = std::pin::pin!(sixth);
    assert!(poll!(&mut sixth).is_pending());
    for slot in &held {
        slot.received(usize::MAX);
    }
    assert!(poll!(&mut sixth).is_ready());
}

#[tokio::test]
async fn a_short_batch_can_prepare_nine_connections_but_send_only_six_requests() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let mut slots = Vec::new();
    for _ in 0..9 {
        slots.push(origins.admit(&origin, Some(128 << 10), false).await);
    }
    for slot in &slots[..6] {
        slot.wait(|| Ok(())).now_or_never().unwrap().unwrap();
    }
    let mut seventh = std::pin::pin!(slots[6].wait(|| Ok(())));
    for slot in &slots[..6] {
        assert!(poll!(&mut seventh).is_pending());
        slot.received(usize::MAX);
        assert!(!slots[6].prefer_pool());
    }
    seventh.await.unwrap();
    for slot in &slots[7..] {
        slot.wait(|| Ok(())).now_or_never().unwrap().unwrap();
    }
}

#[tokio::test]
async fn a_throttle_cancels_prepared_requests_before_any_lease_is_released() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let mut hold = Vec::new();
    for _ in 0..5 {
        let slot = origins.admit(&origin, None, true).await;
        slot.wait(|| Ok(())).await.unwrap();
        hold.push(slot);
    }
    let waiting = origins.admit(&origin, None, true).await;
    let mut ready = std::pin::pin!(waiting.wait(|| Ok(())));
    assert!(poll!(&mut ready).is_pending());
    hold[0].throttle(429);
    assert!(matches!(
        ready.now_or_never(),
        Some(Err(super::TransferError::CoolingDown(429)))
    ));
}

#[tokio::test(start_paused = true)]
async fn a_fast_first_reply_allows_http1_pooling_only_during_the_opening() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let first = origins.admit(&origin, None, true).await;
    let next = origins.admit(&origin, None, true).await;
    assert!(!next.prefer_pool());
    first.received(usize::MAX);
    tokio::time::advance(std::time::Duration::from_millis(449)).await;
    assert!(next.prefer_pool());
    tokio::time::advance(std::time::Duration::from_millis(1)).await;
    assert!(!next.prefer_pool());
}

#[tokio::test]
async fn a_finished_body_cannot_open_a_fifth_unconfirmed_probe() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let mut live = Vec::new();
    for _ in 0..9 {
        let slot = origins.admit(&origin, None, true).await;
        slot.wait(|| Ok(())).await.unwrap();
        slot.received(usize::MAX);
        live.push(slot);
    }
    let mut probes = Vec::new();
    for _ in 0..4 {
        let slot = origins.admit(&origin, None, true).await;
        slot.wait(|| Ok(())).now_or_never().unwrap().unwrap();
        assert!(!slot.prefer_pool());
        probes.push(slot);
    }
    drop(live.pop());
    let next = origins.admit(&origin, None, true).await;
    let mut ready = std::pin::pin!(next.wait(|| Ok(())));
    assert!(poll!(&mut ready).is_pending());
    probes[0].received(usize::MAX);
    ready.now_or_never().unwrap().unwrap();
    drop(live.pop());
    let last = origins.admit(&origin, None, true).await;
    let mut waiting = std::pin::pin!(last.wait(|| Ok(())));
    assert!(poll!(&mut waiting).is_pending());
    drop(probes.pop());
    waiting.now_or_never().unwrap().unwrap();
}

fn reject(slot: &Slot, origin: &url::Origin) -> crate::retry::Cooldowns {
    use crate::retry::{Attempts, Cooldowns};
    let limits = Cooldowns::default();
    limits.observe(
        origin,
        &axlauncher_network_spi::FetchError::HttpRetryable {
            status: 429,
            retry_after: None,
        },
        &Attempts::default(),
        9,
        Some(slot.peak()),
    );
    limits
}

#[tokio::test]
async fn tiny_responses_in_one_flight_count_even_when_their_bodies_do_not_overlap() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let admit = || origins.admit(&origin, Some(16 << 10), false);
    let mut sent = Vec::new();
    for _ in 0..6 {
        let slot = admit().await;
        slot.wait(|| Ok(())).await.unwrap();
        sent.push(slot);
    }
    let prepared = admit().await;
    let limits = reject(&sent.pop().unwrap(), &origin);
    drop(sent.pop());
    assert_eq!(limits.cap(&origin), 1);
    for (i, slot) in sent.into_iter().enumerate() {
        slot.received(usize::MAX);
        drop(slot);
        assert_eq!(limits.cap(&origin), i + 1);
    }
    // Even a prepared connection needs a send slot before it can count.
    prepared.wait(|| Ok(())).await.unwrap();
    prepared.received(usize::MAX);
    assert_eq!(limits.cap(&origin), 4);
}

#[tokio::test]
async fn serial_successes_cannot_inflate_the_initial_batch_after_a_rejection() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let admit = || origins.admit(&origin, Some(16 << 10), false);
    let held = admit().await;
    for _ in 0..12 {
        let slot = admit().await;
        slot.wait(|| Ok(())).await.unwrap();
        slot.received(usize::MAX);
    }
    assert_eq!(reject(&held, &origin).cap(&origin), 1);
}

#[tokio::test(start_paused = true)]
async fn recovering_small_requests_do_not_bank_a_burst_for_the_end_of_the_cap() {
    check_expiry(16 << 10).await;
}

#[tokio::test(start_paused = true)]
async fn queued_large_requests_rejoin_the_opening_window_after_a_cap_expires() {
    check_expiry(16 << 20).await;
}

#[derive(Default)]
struct OriginQueue(std::cell::Cell<usize>);

impl axlauncher_network_spi::Network for OriginQueue {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, axlauncher_network_spi::FetchError> {
        self.0.set(self.0.get() + 1);
        if self.0.get() <= 6 {
            return Ok(Vec::new());
        }
        std::future::pending().await
    }
}

async fn check_expiry(size: u64) {
    use crate::connections::Lane;
    use crate::resources::{Quota, Quotas};
    use crate::retry::Attempts;
    use crate::retry_tests::{PRIMARY, job};
    use crate::transfer::{Budget, Plan, Transfer, TransferResources};
    use crate::weighted::WeightedConnections;
    use std::num::NonZeroUsize;
    use std::time::Duration;

    let network = OriginQueue::default();
    let origin = Url::parse(PRIMARY).unwrap().origin();
    let limit = NonZeroUsize::new(32).unwrap();
    let resources = TransferResources::new(limit, limit, None);
    let host = Quota::new(limit);
    cap_one_request(&resources, &origin);
    tokio::time::advance(Duration::from_secs(2)).await;
    let run = || async {
        let plan = Plan {
            job: job(std::path::Path::new("unused"), &[PRIMARY], size),
            trusted: true,
            endgame: false,
            hosts: &Quotas::default(),
            limit,
            shares: &WeightedConnections::new(32, 1 << 19),
            budget: &Budget::default(),
        };
        let transfer = Transfer {
            plan: &plan,
            signal: crate::watch::Signal::new(false),
            resources: &resources,
            protocol: super::DownloadProtocol::Http1,
            network: &network,
            source: PRIMARY,
            origin: &origin,
            attempts: &Attempts::default(),
            host: &host,
            share: None,
            asset: false,
            lane: Lane::Regular,
        };
        drop(transfer.open(None, false, None).await.unwrap());
    };
    // Queue every file before the first six responses finish.
    let held = host.acquire().await;
    let all = futures::future::join_all((0..24).map(|_| run()));
    let mut all = std::pin::pin!(tokio::task::unconstrained(all));
    assert!(poll!(&mut all).is_pending());
    assert_eq!(network.0.get(), 0);
    drop(held);
    assert!(poll!(&mut all).is_pending());
    assert_eq!(network.0.get(), 7);
    // Allow the host queue to wake every waiter and send the newly
    // admitted requests. None of their responses will finish.
    let pending = tokio::time::timeout(Duration::from_secs(30), &mut all).await;
    assert!(pending.is_err());
    // Six completed plus six active requests, including the old one.
    assert_eq!(network.0.get(), 12);
}

fn cap_one_request(resources: &crate::transfer::TransferResources, origin: &url::Origin) {
    use crate::retry::Attempts;
    use std::time::Duration;

    resources.cooldowns.observe(
        origin,
        &axlauncher_network_spi::FetchError::HttpRetryable {
            status: 429,
            retry_after: Some(Duration::from_secs(1)),
        },
        &Attempts::default(),
        1,
        None,
    );
}

#[tokio::test]
async fn short_batches_accelerate_only_after_another_full_window_succeeds() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let admit = || origins.admit(&origin, Some(16 << 10), false);
    let held = admit().await;
    for _ in 0..15 {
        let slot = admit().await;
        slot.wait(|| Ok(())).await.unwrap();
        slot.received(usize::MAX);
    }
    assert_eq!(held.window.state().width, 10);
    let slot = admit().await;
    slot.wait(|| Ok(())).await.unwrap();
    slot.received(usize::MAX);
    assert_eq!(held.window.state().width, 18);
}

#[tokio::test]
async fn a_faster_short_batch_still_stops_at_the_recovery_ceiling() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let admit = || origins.admit(&origin, Some(16 << 10), false);
    let held = admit().await;
    for _ in 0..40 {
        let slot = admit().await;
        slot.wait(|| Ok(())).await.unwrap();
        slot.received(12);
    }
    assert_eq!(held.window.state().width, 12);
    let next = admit().await;
    next.wait(|| Ok(())).await.unwrap();
    next.received(usize::MAX);
    assert_eq!(held.window.state().width, 12);
}
