// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_partial_record_after_a_late_handshake_does_not_pin_the_opening_at_five() {
    // Measured after losing a SYN or receiving a late first record. One of
    // the two progressing cold streams is less than one TLS record short.
    for (mib, sample, width) in [
        (16, [212768, 196376, 98072, 65305, 16154], 32),
        (32, [425758, 229144, 179992, 130840, 114456], 39),
    ] {
        let plan = Opening::new(&policy(mib * 2), mib as u64 * MIB).unwrap();
        assert_eq!(
            plan.classify(sample, Duration::from_millis(1800)),
            Decision::Sample
        );
        assert_eq!(
            plan.classify(sample, Duration::from_millis(2100)),
            Decision::Expand(width)
        );
    }
}

#[test]
fn late_but_advancing_cold_peers_can_catch_two_nearly_equal_leaders() {
    let plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    let elapsed = Duration::from_millis(2100);
    let sample = [769824, 720664, 376600, 229145, 179994];
    assert_eq!(plan.classify(sample, elapsed), Decision::Expand(10));
    for (index, n) in [(1, 350 * KIB), (3, 120 * KIB), (4, 48 * KIB)] {
        let mut narrow = sample;
        narrow[index] = n;
        assert_eq!(plan.classify(narrow, elapsed), Decision::Keep);
    }
}
