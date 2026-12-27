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
        slots.last_mut().unwrap().received();
    }
}

async fn fill(origins: &Origins, origin: &url::Origin, slots: &mut Vec<Slot>, width: usize) {
    let start = slots.len();
    for _ in start..width {
        slots.push(origins.admit(origin, None, false).await);
    }
    for slot in &mut slots[start..width - 1] {
        slot.received();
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
        slots[confirmed].received();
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
        let mut slot = origins.admit(&origin, None, false).await;
        assert!(poll!(std::pin::pin!(origins.admit(&origin, None, false))).is_pending());
        slot.received();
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
    for slot in &mut held {
        slot.received();
    }
    assert!(poll!(&mut sixth).is_ready());
}
