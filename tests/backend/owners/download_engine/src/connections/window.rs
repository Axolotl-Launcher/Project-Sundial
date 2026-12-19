// SPDX-FileCopyrightText: 2026 Axolotl Team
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
