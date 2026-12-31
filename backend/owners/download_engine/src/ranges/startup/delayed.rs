// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{BURST, Decision, GROUP, KIB, Opening};
use std::time::Duration;

const DELAYED_AFTER: std::time::Duration = Duration::from_secs(2);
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
            let scale = (baseline.at.as_secs_f64() / elapsed.as_secs_f64()).max(0.5);
            return self.expand((fastest as f64 * scale) as u64, false);
        }
        let interval = elapsed - baseline.at;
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

    fn accelerating(self, gains: [u64; GROUP], high: u64, interval: Duration) -> Decision {
        let peers = gains.into_iter().filter(|&n| n * 2 + 16 * KIB >= high);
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
