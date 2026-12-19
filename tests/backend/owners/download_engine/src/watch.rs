// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::retry_tests::paused;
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
