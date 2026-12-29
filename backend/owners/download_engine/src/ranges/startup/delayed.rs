// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Compare progress from a common baseline when handshakes finish far apart.

use super::{BURST, Decision, GROUP, KIB, Opening};
use std::time::Duration;

/// Delay before a delayed startup check runs.
const DELAYED_AFTER: std::time::Duration = Duration::from_secs(2);
/// Minimum interval between delayed rechecks.
const RECHECK_FLOOR: std::time::Duration = Duration::from_millis(600);

pub(crate) const INTERVAL: Duration = Duration::from_millis(900);

#[derive(Clone, Copy)]
pub(super) struct Baseline {
    at: Duration,
    moved: [u64; GROUP],
    later: Option<(Duration, [u64; GROUP])>,
}

impl Opening {
    pub(super) fn measure(&mut self, moved: [u64; GROUP], elapsed: Duration) -> Decision {
        let decision = self.classify(moved, elapsed);
        let fastest = moved[0].max(moved[1]);
        if let Some(baseline) = self.delayed {
            return self.recheck(baseline, moved, elapsed, decision);
        }
        // Even a small file can pass the progress threshold before the
        // last peers are ready. Keep the original streams running.
        if self.width >= 32
            && elapsed >= DELAYED_AFTER
            && fastest < 1536 * KIB
            && matches!(decision, Decision::Keep | Decision::Reuse)
        {
            self.delayed = Some(Baseline {
                at: elapsed,
                moved,
                later: None,
            });
            return Decision::Sample;
        }
        decision
    }

    fn recheck(
        &mut self,
        mut baseline: Baseline,
        moved: [u64; GROUP],
        elapsed: Duration,
        decision: Decision,
    ) -> Decision {
        let fastest = moved[0].max(moved[1]);
        if fastest < 1024 * KIB && matches!(decision, Decision::Expand(_)) {
            // Extra sampling time must not count as extra throughput.
            let scale = (baseline.at.as_secs_f64() / elapsed.as_secs_f64()).max(0.5);
            return self.expand((fastest as f64 * scale) as u64, false);
        }
        let interval = elapsed - baseline.at;
        // When two peers still have no data, the first interval includes
        // setup time. Save one overlapping sample without moving the
        // deadline or delaying an expansion on the original evidence.
        if baseline.later.is_none()
            && fastest >= 1024 * KIB
            && (RECHECK_FLOOR..=INTERVAL).contains(&interval)
            && baseline.moved[2..].iter().filter(|&&n| n == 0).count() >= 2
        {
            baseline.later = Some((elapsed, moved));
            self.delayed = Some(baseline);
        }
        if interval < INTERVAL {
            return Decision::Sample;
        }
        let since = |start: [u64; GROUP]| {
            let gains = std::array::from_fn(|i| moved[i].saturating_sub(start[i]));
            let high = gains.into_iter().max().unwrap_or_default();
            (gains, high)
        };
        let (gains, high) = since(baseline.moved);
        // ACKs can arrive in one burst while the leader is still below
        // one MiB. Do not split on that burst without matching peers.
        if fastest < 1024 * KIB && high <= BURST {
            return match self.classify(gains, elapsed) {
                expand @ Decision::Expand(_) => expand,
                _ if interval < INTERVAL * 2 => Decision::Sample,
                _ => decision,
            };
        }
        let first = self.accelerating(gains, high, interval);
        let Some((at, start)) = baseline.later else {
            return first;
        };
        if matches!(first, Decision::Expand(_)) || elapsed - at < INTERVAL {
            return first;
        }
        let (recent, peak) = since(start);
        if peak > BURST {
            self.accelerating(recent, peak, interval)
        } else {
            first
        }
    }

    // A shared path leaving slow start can produce a burst on several
    // streams. Require four peers within a factor of two, allowing one
    // TLS record at the sample boundary. Otherwise avoid repeated splits.
    fn accelerating(self, gains: [u64; GROUP], high: u64, interval: Duration) -> Decision {
        let peers = gains.into_iter().filter(|&n| n * 2 + 16 * KIB >= high);
        // Two leaders can accelerate together while two cold peers
        // barely clear half their gain and the last peer hardly moves.
        // Compare the entire cold group with the pair over the same interval.
        let [head, warm, a, b, c] = gains;
        let keeping_up = (a + b + c + 16 * KIB) * 3 >= (head + warm) * 2;
        if high >= 64 * KIB && peers.count() >= 4 && keeping_up {
            self.expand(high, false)
        } else if interval < INTERVAL * 2 {
            Decision::Sample
        } else {
            Decision::Keep
        }
    }
}
