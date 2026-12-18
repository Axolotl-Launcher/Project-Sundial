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
                slow(&signal, estimate, None, &Rates::default()).await,
                empirical
            );
            assert_eq!(start.elapsed(), Duration::from_millis(ms));
        }
    });
}
#[test]
fn a_stalled_body_needs_four_seconds_without_progress() {
    paused(async {
        let signal = Signal::default();
        signal.sent();
        signal.received();
        let start = Instant::now();
        assert!(!slow(&signal, Estimate::default(), None, &Rates::default()).await);
        assert_eq!(start.elapsed(), Duration::from_secs(4));
    });
}
