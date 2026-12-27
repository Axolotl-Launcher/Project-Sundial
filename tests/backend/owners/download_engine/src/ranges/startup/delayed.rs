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

#[test]
fn a_burst_just_below_one_mib_cannot_expand_without_matching_peers() {
    let mut plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    // On a 160 kbps uplink the first two streams gained 432 and 288 KiB.
    // None of the cold connections gained even half of the leading burst.
    let before = [573216, 212760, 81688, 65305, 48922];
    let after = [1015584, 507672, 229144, 179993, 163610];
    for (ms, moved, expected) in [
        (2055, before, Decision::Sample),
        (3068, after, Decision::Sample),
        (3855, after, Decision::Keep),
    ] {
        assert_eq!(plan.measure(moved, Duration::from_millis(ms)), expected);
    }
}

#[test]
fn four_matching_gains_still_unlock_the_next_group_below_one_mib() {
    let mut plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    let before = [573216, 212760, 81688, 65305, 48922];
    let after = [1015584, 507672, 327448, 327448, 163610];
    assert_eq!(
        plan.measure(before, Duration::from_millis(2055)),
        Decision::Sample
    );
    assert_eq!(
        plan.measure(after, Duration::from_millis(3068)),
        Decision::Expand(18)
    );
}

#[test]
fn two_fast_leaders_and_two_half_speed_peers_do_not_prove_a_cap() {
    // At 160 kbps upstream, two cold peers barely cleared half the
    // fastest gain while the third gained just 32 KiB. Splitting into
    // 24 ranges delayed acknowledgements for the streams already running.
    let mut plan = Opening::new(&policy(64), 32 * MIB).unwrap();
    let before = [1163038, 622360, 294680, 245528, 16152];
    let after = [1834782, 1261336, 655128, 589592, 48920];
    for (ms, moved, expected) in [
        (2189, before, Decision::Sample),
        (3092, after, Decision::Sample),
        (3989, after, Decision::Keep),
    ] {
        assert_eq!(plan.measure(moved, Duration::from_millis(ms)), expected);
    }
}

#[test]
fn late_connections_can_still_expand_with_one_record_of_skew() {
    // Delayed headers on a 4 Mbps per-stream path. The three cold
    // connections together gained about 688 KiB against the pair's 1040 KiB.
    let mut plan = Opening::new(&policy(64), 32 * MIB).unwrap();
    let before = [737054, 343832, 130840, 0, 0];
    let after = [1310494, 835352, 409368, 294680, 130840];
    assert_eq!(
        plan.measure(before, Duration::from_millis(2174)),
        Decision::Sample
    );
    assert_eq!(
        plan.measure(after, Duration::from_millis(3083)),
        Decision::Expand(29)
    );
}

#[test]
fn peers_that_started_after_the_baseline_can_still_prove_a_cap() {
    // At least two cold peers were waiting for headers at the first
    // measurement. Their gains only matched after the next two ticks.
    for (mib, width, before, later, after, expected) in [
        (
            16,
            32,
            [671520, 343832, 0, 0, 0],
            [1195808, 638744, 179992, 32537, 32538],
            [1638176, 1097496, 605976, 360217, 360218],
            18,
        ),
        (
            64,
            64,
            [868126, 114455, 0, 0, 0],
            [1310494, 392983, 147224, 130840, 65304],
            [1736478, 622359, 540440, 392984, 343832],
            64,
        ),
    ] {
        let mut plan = Opening::new(&policy(width), mib * MIB).unwrap();
        for (ms, moved, result) in [
            (2100, before, Decision::Sample),
            (2700, later, Decision::Sample),
            (3599, after, Decision::Sample),
            (3600, after, Decision::Expand(expected)),
        ] {
            assert_eq!(plan.measure(moved, Duration::from_millis(ms)), result);
        }
    }
}

#[test]
fn a_second_measurement_cannot_extend_the_window_or_split_on_a_shared_burst() {
    let mut plan = Opening::new(&policy(64), 32 * MIB).unwrap();
    for (ms, moved, result) in [
        (2100, [800, 192, 64, 0, 0], Decision::Sample),
        (2700, [1280, 500, 192, 96, 32], Decision::Sample),
        (3600, [1936, 1124, 544, 432, 64], Decision::Sample),
        (3900, [1936, 1124, 544, 432, 64], Decision::Keep),
    ] {
        assert_eq!(
            plan.measure(moved.map(|n| n * KIB), Duration::from_millis(ms)),
            result
        );
    }
}
