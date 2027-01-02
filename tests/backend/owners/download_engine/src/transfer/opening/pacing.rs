// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Origins, Slot};
use futures::{FutureExt, poll};
use url::Url;

async fn open_batch(origins: &Origins, origin: &url::Origin, latency_ms: u64) -> Slot {
    let held = origins.admit(origin, Some(16 << 10), false).await;
    tokio::time::advance(std::time::Duration::from_millis(latency_ms)).await;
    for _ in 0..6 {
        let slot = origins.admit(origin, Some(16 << 10), false).await;
        slot.wait(|| Ok(())).now_or_never().unwrap().unwrap();
        slot.received(usize::MAX);
    }
    held
}

#[tokio::test(start_paused = true)]
async fn a_paused_tiny_batch_cannot_release_all_overdue_sends_at_once() {
    use std::time::Duration;
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let _held = open_batch(&origins, &origin, 600).await;
    let mut slots = Vec::new();
    for _ in 0..9 {
        slots.push(origins.admit(&origin, Some(16 << 10), false).await);
    }
    for slot in &slots[..4] {
        slot.wait(|| Ok(())).now_or_never().unwrap().unwrap();
    }
    let mut sends = std::pin::pin!(futures::future::join_all(
        slots[4..].iter().map(|slot| slot.wait(|| Ok(())))
    ));
    assert!(poll!(&mut sends).is_pending());
    tokio::time::advance(Duration::from_millis(300)).await;
    assert!(poll!(&mut sends).is_pending());
    let large = origins.admit(&origin, Some(16 << 20), true).await;
    large.wait(|| Ok(())).now_or_never().unwrap().unwrap();
    tokio::time::timeout(Duration::from_millis(5), sends)
        .await
        .unwrap()
        .into_iter()
        .for_each(|result| result.unwrap());
}

#[tokio::test(start_paused = true)]
async fn throttling_cancels_both_timed_and_queued_sends_in_a_tiny_batch() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let held = open_batch(&origins, &origin, 600).await;
    let admit = || origins.admit(&origin, Some(16 << 10), false);
    for _ in 0..4 {
        admit().await.wait(|| Ok(())).await.unwrap();
    }
    let (first, second) = (admit().await, admit().await);
    let mut a = std::pin::pin!(first.wait(|| Ok(())));
    let mut b = std::pin::pin!(second.wait(|| Ok(())));
    assert!(poll!(&mut a).is_pending());
    assert!(poll!(&mut b).is_pending());
    held.throttle(429);
    for outcome in [a.now_or_never(), b.now_or_never()] {
        assert!(matches!(
            outcome,
            Some(Err(super::TransferError::CoolingDown(429)))
        ));
    }
}

#[tokio::test(start_paused = true)]
async fn a_quick_first_reply_keeps_the_entire_tiny_batch_unpaced() {
    let origins = Origins::default();
    let origin = Url::parse("https://files.invalid/a").unwrap().origin();
    let _held = open_batch(&origins, &origin, 100).await;
    tokio::time::advance(std::time::Duration::from_secs(1)).await;
    for _ in 0..20 {
        let slot = origins.admit(&origin, Some(16 << 10), false).await;
        slot.wait(|| Ok(())).now_or_never().unwrap().unwrap();
        slot.received(usize::MAX);
    }
}
