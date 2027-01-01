// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[tokio::test(start_paused = true)]
async fn window_starts_bounded_and_freezes_to_speed_cap() {
    let mut w = Window::new(256);
    assert_eq!(w.size, 32);
    w.set_rate(Some(NonZeroU64::new(1024 * 1024).unwrap()));
    assert_eq!(w.size, 4);
    w.set_rate(None);
    assert_eq!(w.size, 32);
}

#[tokio::test(start_paused = true)]
async fn grows_reverts_holds_and_backs_off_only_under_load() {
    let mut w = Window::new(256);
    for (bytes, failures, queue, expected) in [
        (100, 0, true, 32),
        (130, 0, true, 64),
        (132, 0, true, 32),
        (150, 0, true, 32),
        (180, 0, true, 32),
        (210, 0, true, 32),
        (250, 0, true, 32),
        (275, 0, true, 36),
        (300, 3, true, 25),
        (310, 5, false, 25),
    ] {
        tokio::time::advance(Duration::from_secs(1)).await;
        w.record_bytes(bytes);
        w.failures = failures;
        w.evaluate(w.size, queue);
        assert_eq!(w.size, expected);
    }
}
#[tokio::test(start_paused = true)]
async fn tiny_work_uses_completions_and_respects_the_user_cap() {
    let mut w = Window::new(40);
    for files in [10, 13] {
        tokio::time::advance(Duration::from_secs(1)).await;
        w.tiny = files;
        w.completed = files;
        w.evaluate(32, true);
    }
    assert_eq!(w.size, 40);
    w.set_rate(NonZeroU64::new(4 * 1024 * 1024));
    assert_eq!(w.size, 16);
    w.set_cap(5);
    assert_eq!(w.size, 5);
}

#[tokio::test(start_paused = true)]
async fn steady_asset_load_trials_more_slots_and_reverts_without_a_gain() {
    let mut w = Window::new(256);
    assert!(w.begin_assets());
    for (completed, expected) in [(100, 64), (100, 128), (195, 256), (196, 128)] {
        tokio::time::advance(Duration::from_secs(1)).await;
        (0..completed).for_each(|_| w.record_complete(true));
        w.evaluate(w.size, true);
        assert_eq!(w.size, expected);
        assert!(!w.begin_assets());
    }
    w.set_rate(NonZeroU64::new(4 * 1024 * 1024));
    assert!(!w.begin_assets());
    assert_eq!(w.size, 16);
}

#[tokio::test(start_paused = true)]
async fn one_asset_outage_does_not_reduce_a_productive_global_window() {
    let mut w = Window::new(256);
    w.begin_assets();
    let origin = url::Url::parse("https://official.test").unwrap().origin();
    for _ in 0..8 {
        w.record_failure(Some(origin.clone()));
    }
    w.record_complete(true);
    tokio::time::advance(Duration::from_secs(1)).await;
    w.evaluate(w.size, true);
    assert_eq!(w.size, 64);
}

#[tokio::test(start_paused = true)]
async fn hot_batches_expand_only_under_demand_and_stay_under_caps() {
    let mut w = Window::new(200);
    assert!(w.begin_assets());
    for _ in 0..512 {
        w.record_complete(true);
    }
    assert_eq!(w.size, 64);
    w.note_saturation();
    for _ in 0..32 {
        w.record_complete(true);
    }
    assert_eq!(w.size, 128);
    w.note_saturation();
    for _ in 0..64 {
        w.record_complete(true);
    }
    assert_eq!(w.size, 200);
    w.set_rate(NonZeroU64::new(1024 * 1024));
    w.note_saturation();
    for _ in 0..256 {
        w.record_complete(true);
    }
    assert_eq!(w.size, 4);
}

#[tokio::test(start_paused = true)]
async fn a_quiet_interval_clears_partial_batch_progress() {
    let mut w = Window::new(256);
    w.begin_assets();
    w.note_saturation();
    for _ in 0..31 {
        w.record_complete(true);
    }
    tokio::time::advance(Duration::from_secs(1)).await;
    w.evaluate(w.size, true);
    w.note_saturation();
    w.record_complete(true);
    assert_eq!(w.size, 64);
    for _ in 0..31 {
        w.record_complete(true);
    }
    assert_eq!(w.size, 128);
}
