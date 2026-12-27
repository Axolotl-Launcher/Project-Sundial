// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_shared_path_leaving_slow_start_cannot_expand_on_an_ack_burst() {
    // The leading pair sped up and so did the cold peers, but only
    // one of those peers could match even half the fastest gain.
    for (mib, before, after) in [
        (
            32,
            [999198, 474904, 245528, 196376, 65304],
            [1621790, 933656, 458520, 442136, 196376],
        ),
        (
            64,
            [999198, 507671, 229144, 196376, 81688],
            [1572638, 999191, 524056, 442136, 212760],
        ),
    ] {
        let mut plan = Opening::new(&policy(64), mib * MIB).unwrap();
        for (ms, moved, expected) in [
            (2108, before, Decision::Sample),
            (3011, after, Decision::Sample),
            (3908, after, Decision::Keep),
        ] {
            assert_eq!(plan.measure(moved, Duration::from_millis(ms)), expected);
        }
    }
}

#[test]
fn four_comparable_gains_reveal_a_cap_even_after_one_mib() {
    let mut plan = Opening::new(&policy(64), 32 * MIB).unwrap();
    let before = [851742, 343832, 163608, 0, 0];
    let after = [1326878, 753432, 442136, 311064, 179992];
    assert_eq!(
        plan.measure(before, Duration::from_millis(2115)),
        Decision::Sample
    );
    assert_eq!(
        plan.measure(after, Duration::from_millis(3019)),
        Decision::Expand(35)
    );
}

#[test]
fn a_smaller_file_can_make_progress_before_the_cold_peers_catch_up() {
    let mut plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    let before = [753440, 392984, 327448, 212761, 147226];
    let after = [1359648, 753432, 687896, 442137, 589594];
    assert_eq!(
        plan.measure(before, Duration::from_millis(2114)),
        Decision::Sample
    );
    assert_eq!(
        plan.measure(after, Duration::from_millis(3018)),
        Decision::Expand(13)
    );
}
