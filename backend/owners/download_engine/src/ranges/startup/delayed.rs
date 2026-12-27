// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Compare progress from a common baseline when handshakes finish far apart.

use super::{BURST, Decision, GROUP, KIB, Opening};
use std::time::Duration;

const INTERVAL: Duration = Duration::from_millis(900);

#[derive(Clone, Copy)]
pub(super) struct Baseline {
    at: Duration,
    moved: [u64; GROUP],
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
            && elapsed >= Duration::from_secs(2)
            && fastest < 1536 * KIB
            && matches!(decision, Decision::Keep | Decision::Reuse)
        {
            self.delayed = Some(Baseline { at: elapsed, moved });
            return Decision::Sample;
        }
        decision
    }

    fn recheck(
        self,
        baseline: Baseline,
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
        if interval < INTERVAL {
            return Decision::Sample;
        }
        let gains = std::array::from_fn(|i| moved[i].saturating_sub(baseline.moved[i]));
        // ACKs can arrive in one burst while the leader is still below
        // one MiB. Do not split on that burst without matching peers.
        let high = gains.into_iter().max().unwrap_or_default();
        if fastest >= 1024 * KIB || high > BURST {
            return self.accelerating(gains, high, interval);
        }
        match self.classify(gains, elapsed) {
            expand @ Decision::Expand(_) => expand,
            _ if interval < INTERVAL * 2 => Decision::Sample,
            _ => decision,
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
