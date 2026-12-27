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

#[test]
fn comparable_recent_progress_can_open_the_second_group_at_six_hundred_ms() {
    let mut plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    let elapsed = Duration::from_millis(600);
    // The second stream completed the handshake later. Its total is still
    // small, but both streams have delivered multiple records this interval.
    for (previous, sample) in [
        ([48928, 0], [81696, 32536, 0, 0, 0]),
        ([98080, 16152], [229152, 81688, 0, 0, 0]),
        ([16152, 98080], [81688, 229152, 0, 0, 0]),
    ] {
        plan.previous = previous;
        assert_eq!(plan.classify(sample, elapsed), Decision::Expand(32));
        plan.reset_sample();
        assert_eq!(plan.classify(sample, elapsed), Decision::Sample);
    }
}

#[test]
fn one_accelerating_or_stalled_peer_cannot_open_the_second_group() {
    let mut plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    for (previous, sample) in [
        ([48, 16], [160, 64, 0, 0, 0]),
        ([80, 16], [144, 16, 0, 0, 0]),
        ([96, 16], [96, 160, 0, 0, 0]),
        ([96, 16], [224, 80, 16, 0, 0]),
        ([112, 48], [288, 144, 0, 0, 0]),
    ] {
        plan.previous = previous.map(|n| n * KIB);
        assert_eq!(
            plan.classify(sample.map(|n| n * KIB), Duration::from_millis(600)),
            Decision::Sample
        );
    }
}

#[test]
fn the_probe_does_not_leave_half_a_fast_file_on_one_stream() {
    for width in [32, 48, 64] {
        let p = policy(width);
        let total = width as u64 * MIB / 2;
        let plan = Opening::new(&p, total).unwrap();
        for quick in [true, false] {
            let mut work = plan.layout();
            let first = work.next().unwrap().interval();
            plan.confirm(&mut work, quick);
            let warm = work.next().unwrap().interval();
            assert!(first.end < total / 2);
            assert!(warm.end - warm.start >= total / 5);
            assert_eq!(warm.end, total);
        }
    }
}

#[test]
fn the_last_connections_in_a_wide_opening_get_less_work_to_finish() {
    // Equal bytes per slot, but twice as many waves of response headers.
    let mut previous = None;
    for width in [32, 48, 64] {
        let p = policy(width);
        let mut plan = Opening::new(&p, width as u64 * MIB).unwrap();
        let (mut work, mut segments) = group(plan, &p);
        segments.set_endgame(true);
        assert_eq!(
            plan.assess(&mut work, &segments, Duration::from_millis(900)),
            Decision::Expand(width)
        );
        let lengths = std::iter::from_fn(|| work.next())
            .map(|item| item.interval())
            .map(|r| r.end - r.start)
            .collect::<Vec<_>>();
        assert_eq!(lengths.len(), width - GROUP);
        assert!(lengths.windows(2).all(|pair| pair[0] >= pair[1]));
        let first = lengths[0];
        let last = *lengths.last().unwrap();
        assert!(last >= segments.opening_floor());
        if let Some((long, short)) = previous {
            assert!(first > long && last < short, "{width}: {lengths:?}");
        }
        if width == 64 {
            assert!(first - last >= MIB);
        }
        previous = Some((first, last));
    }
}

#[test]
fn a_shared_slow_start_can_pass_the_byte_threshold_on_both_streams() {
    let mut plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    // Headers arrived separately from the first record. The leading
    // stream more than tripled its total in a single sample.
    plan.previous = [32 * KIB, 16 * KIB];
    for sample in [[112, 64, 0, 0, 0], [128, 48, 0, 0, 0]] {
        assert_eq!(
            plan.classify(sample.map(|n| n * KIB), Duration::from_millis(600)),
            Decision::Sample
        );
    }
    plan.previous = [112 * KIB, 64 * KIB];
    assert_eq!(
        plan.classify(
            [245, 165, 48, 48, 48].map(|n| n * KIB),
            Duration::from_millis(900)
        ),
        Decision::Expand(32)
    );
}
