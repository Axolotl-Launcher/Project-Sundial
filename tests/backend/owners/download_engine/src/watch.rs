// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::hedge::slow::slow;
use crate::retry_tests::paused;
use axlauncher_network_spi::Estimate;
#[test]
fn cold_races_and_content_have_distinct_header_deadlines() {
    paused(async {
        for (empirical, ms) in [(true, 250), (false, 2000)] {
            let signal = Signal::default();
            signal.sent();
            let start = Instant::now();
            let estimate = Estimate {
                empirical,
                ..Estimate::default()
            };
            assert_eq!(
                slow(&signal, estimate, None, &Rates::default(), || false).await,
                empirical
            );
            assert_eq!(start.elapsed(), Duration::from_millis(ms));
        }
    });
}

#[test]
fn equally_busy_transfers_do_not_race_each_other() {
    paused(async {
        let rates = Rates::default();
        assert_eq!(first_slow_transfer(&rates, [12; 8]).await, None);
        assert_eq!(first_slow_transfer(&rates, [20; 8]).await, None);
        assert_eq!(
            first_slow_transfer(&rates, [20, 20, 4, 20, 20, 20, 20, 20]).await,
            Some(2)
        );
    });
}

#[test]
fn fast_completions_distinguish_a_throttled_source_until_the_window_expires() {
    paused(async {
        let rates = Rates::default();
        for _ in 0..4 {
            rates.completed(1 << 20, Duration::from_millis(50));
        }
        assert!(first_slow_transfer(&rates, [20; 4]).await.is_some());
        tokio::time::advance(WINDOW).await;
        assert_eq!(first_slow_transfer(&rates, [20; 4]).await, None);
    });
}

async fn first_slow_transfer<const N: usize>(
    rates: &Rates,
    kib_per_second: [u64; N],
) -> Option<usize> {
    let signals: [Signal; N] = std::array::from_fn(|_| Signal::default());
    let detectors = signals.iter().map(|signal| {
        signal.sent();
        signal.received();
        Box::pin(slow(
            signal,
            Estimate::default(),
            Some(1 << 20),
            rates,
            || false,
        ))
    });
    let mut first = std::pin::pin!(futures::future::select_all(detectors));
    assert!(futures::poll!(&mut first).is_pending());
    for _ in 0..32 {
        for (signal, speed) in signals.iter().zip(kib_per_second) {
            signal.bytes.fetch_add(speed * 1024 / 4, Relaxed);
        }
        tokio::time::advance(TICK).await;
        if let std::task::Poll::Ready((_, index, _)) = futures::poll!(&mut first) {
            return Some(index);
        }
    }
    None
}

#[test]
fn a_stalled_body_is_detected_before_the_tail_budget() {
    paused(async {
        let signal = Signal::default();
        signal.sent();
        signal.received();
        let start = Instant::now();
        assert!(
            !slow(
                &signal,
                Estimate::default(),
                None,
                &Rates::default(),
                || false
            )
            .await
        );
        assert_eq!(start.elapsed(), Duration::from_millis(1250));
    });
}

#[test]
fn endgame_halves_the_header_delay_with_a_one_second_floor() {
    paused(async {
        let signal = Signal::default();
        signal.sent();
        let start = Instant::now();
        let estimate = Estimate {
            ttfb: Some(Duration::from_millis(100)),
            ..Estimate::default()
        };
        assert!(!slow(&signal, estimate, None, &Rates::default(), || true).await);
        assert_eq!(start.elapsed(), Duration::from_secs(1));
    });
}

#[test]
fn stalled_endgame_is_detected_within_one_second() {
    paused(async {
        let signal = Signal::default();
        signal.sent();
        signal.received();
        let start = Instant::now();
        assert!(
            !slow(
                &signal,
                Estimate::default(),
                None,
                &Rates::default(),
                || true
            )
            .await
        );
        assert!(start.elapsed() <= Duration::from_secs(1));
    });
}

#[test]
fn opening_time_and_body_pace_exclude_queueing_and_handshakes() {
    paused(async {
        let signal = Signal::default();
        sleep(Duration::from_secs(2)).await;
        signal.sent();
        sleep(Duration::from_millis(200)).await;
        assert!(signal.header_time().is_none());
        signal.received();
        signal.bytes.store(128 * 1024, Relaxed);
        sleep(Duration::from_secs(2)).await;
        assert!(signal.moving());
        assert_eq!(signal.header_time(), Some(Duration::from_millis(200)));
        sleep(Duration::from_millis(1)).await;
        assert!(!signal.moving());
    });
}

#[test]
fn only_the_initial_unmeasured_range_gets_an_extra_tick_for_its_handshake() {
    paused(async {
        for (ranged, ttfb, ms) in [
            (false, None, 1000),
            (true, None, 1250),
            (true, Some(100), 1000),
        ] {
            let signal = Signal::default();
            signal.ranged.store(ranged, Relaxed);
            signal.sent();
            let start = Instant::now();
            let estimate = Estimate {
                ttfb: ttfb.map(Duration::from_millis),
                ..Estimate::default()
            };
            assert!(!slow(&signal, estimate, None, &Rates::default(), || true).await);
            assert_eq!(start.elapsed(), Duration::from_millis(ms));
        }
    });
}

#[test]
fn a_slow_last_buffer_needs_a_sustained_slowdown_and_an_empty_queue() {
    paused(async {
        let signal = Signal::default();
        signal.sent();
        signal.received();
        signal.bytes.store(384 * 1024, Relaxed);
        let rates = Rates::default();
        let closing = std::cell::Cell::new(false);
        let mut watch = std::pin::pin!(lagging(
            &rates,
            &signal,
            || 48 * 1024,
            || closing.get(),
            true
        ));
        assert!(futures::poll!(&mut watch).is_pending());
        for _ in 0..6 {
            signal.bytes.fetch_add(1024, Relaxed);
            tokio::time::advance(Duration::from_millis(201)).await;
            assert!(futures::poll!(&mut watch).is_pending());
        }
        closing.set(true);
        for ready in [false, true] {
            signal.bytes.fetch_add(1024, Relaxed);
            tokio::time::advance(Duration::from_millis(201)).await;
            assert_eq!(futures::poll!(&mut watch).is_ready(), ready);
        }
    });
}

#[test]
fn a_fast_prefix_cannot_hide_a_sustained_drop_above_the_trickle_floor() {
    paused(async {
        let signal = Signal::default();
        signal.sent();
        signal.received();
        signal.bytes.store(8 << 20, Relaxed);
        let rates = Rates::default();
        rates.completed(1 << 20, Duration::from_secs(1));
        rates.completed(2 << 20, Duration::from_secs(1));
        let mut watch = std::pin::pin!(lagging(&rates, &signal, || 1 << 20, || true, true));
        assert!(futures::poll!(&mut watch).is_pending());
        for _ in 0..4 {
            signal.bytes.fetch_add(16 * 1024, Relaxed);
            tokio::time::advance(Duration::from_millis(201)).await;
            assert!(futures::poll!(&mut watch).is_pending());
        }
        signal.bytes.fetch_add(16 * 1024, Relaxed);
        tokio::time::advance(Duration::from_millis(201)).await;
        assert!(futures::poll!(&mut watch).is_ready());
    });
}

#[test]
fn a_cold_same_source_range_can_accelerate_past_its_first_records() {
    paused(async {
        let signal = Signal::default();
        signal.sent();
        signal.received();
        let rates = Rates::default();
        rates.completed(1 << 20, Duration::from_secs(1));
        rates.completed(1 << 20, Duration::from_secs(1));
        let mut watch = std::pin::pin!(lagging(&rates, &signal, || 1 << 20, || false, true));
        assert!(futures::poll!(&mut watch).is_pending());
        for kib in [16, 16, 16, 32, 64, 128, 192, 256] {
            signal.bytes.fetch_add(kib * 1024, Relaxed);
            tokio::time::advance(Duration::from_millis(201)).await;
            assert!(futures::poll!(&mut watch).is_pending());
        }
    });
}

#[test]
fn a_fast_tail_needs_both_a_drop_and_time_to_recover() {
    let rate = 80. * 1024.;
    let age = Duration::from_secs(4);
    let left = 1024. * 1024.;
    let bytes = 8 << 20;
    assert!(trickling(bytes, age, rate, left, Some(8. * rate)));
    assert!(!trickling(
        384 * 1024,
        Duration::from_secs(1),
        rate,
        left,
        Some(8. * rate)
    ));
    assert!(!trickling(bytes, age, rate, left, None));
    assert!(!trickling(bytes, age, rate, left, Some(2. * rate)));
    assert!(!trickling(bytes, age, rate, 2. * rate, Some(8. * rate)));
    assert!(!trickling(512 * 1024, age, rate, left, Some(8. * rate)));
}
