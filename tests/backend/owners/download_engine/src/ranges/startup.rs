// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_network_spi::DownloadProtocol;

const MIB: u64 = KIB * KIB;

fn policy(width: usize) -> Profile {
    Profile {
        parallelism: width,
        min_split: MIB / 2,
        protocol: DownloadProtocol::Http1,
        parallel_start: true,
        probe_unknown: false,
        endgame: true,
    }
}

#[test]
fn a_custom_split_floor_or_connection_limit_bounds_the_opening() {
    let mut p = policy(32);
    assert!(Opening::new(&p, 16 * MIB - 1).is_none());
    assert!(Opening::new(&p, 16 * MIB).is_some());
    p.min_split = 2 * MIB;
    assert!(Opening::new(&p, 32 * MIB).is_none());
    p.parallelism = 24;
    assert!(Opening::new(&p, 128 * MIB).is_none());
    assert_eq!(
        opening(&p, 96 * MIB, 24).next().unwrap().interval().end,
        4 * MIB
    );
}

#[test]
fn compare_peers_that_started_together_before_expanding() {
    use Decision::*;
    let plan = Opening::new(&policy(64), 64 * MIB).unwrap();
    let classify = |ms, sample: [u64; GROUP]| {
        plan.classify(sample.map(|n| n * KIB), Duration::from_millis(ms))
    };
    assert_eq!(classify(600, [160, 80, 16, 16, 16]), Sample);
    assert_eq!(classify(600, [112, 64, 0, 0, 0]), Expand(64));
    assert_eq!(classify(600, [127, 47, 0, 0, 0]), Sample);
    assert_eq!(classify(1200, [96, 32, 32, 32, 32]), Expand(64));
    assert_eq!(classify(900, [160, 112, 16, 16, 0]), Sample);
    assert_eq!(classify(900, [160, 112, 32, 32, 16]), Expand(64));
    assert_eq!(classify(1500, [768, 720, 416, 416, 400]), Expand(42));
    assert_eq!(classify(1500, [1600, 720, 128, 128, 128]), Keep);
    assert_eq!(classify(2100, [768, 320, 64, 80, 80]), Reuse);
    assert_eq!(classify(2100, [192, 96, 96, 96, 96]), Expand(64));
}

#[test]
fn a_steady_pair_can_split_before_the_cold_peers_catch_up() {
    let p = policy(64);
    let mut plan = Opening::new(&p, 32 * MIB).unwrap();
    let (mut work, segments) = group(plan, &p);
    let record = |sample: [u64; GROUP]| {
        for (stream, n) in segments.opening(GROUP).unwrap().iter().zip(sample) {
            stream.record_written_for_test(stream.request().start + n * KIB);
        }
    };
    record([240, 128, 64, 64, 48]);
    assert_eq!(
        plan.assess(&mut work, &segments, Duration::from_millis(600)),
        Decision::Sample
    );
    record([512, 320, 80, 64, 64]);
    assert_eq!(
        plan.assess(&mut work, &segments, Duration::from_millis(900)),
        Decision::Expand(51)
    );
    assert_eq!(std::iter::from_fn(|| work.next()).count(), 51 - GROUP);
}

#[test]
fn bursts_pauses_and_uneven_growth_do_not_trigger_early_expansion() {
    let mut plan = Opening::new(&policy(64), 32 * MIB).unwrap();
    let moved = [512, 320, 64, 64, 64].map(|n| n * KIB);
    let elapsed = Duration::from_millis(900);
    for previous in [[128, 32], [512, 320], [256, 224]] {
        plan.previous = previous.map(|n| n * KIB);
        assert_eq!(plan.classify(moved, elapsed), Decision::Sample);
    }
    plan.previous = [240 * KIB, 96 * KIB];
    assert_eq!(
        plan.classify(moved, Duration::from_millis(1200)),
        Decision::Sample
    );
    assert_eq!(
        plan.classify([512, 320, 16, 16, 16].map(|n| n * KIB), elapsed),
        Decision::Sample
    );
    plan.reset_sample();
    assert_eq!(plan.classify(moved, elapsed), Decision::Sample);
}

#[test]
fn late_first_records_on_a_narrow_uplink_do_not_unlock_a_large_group() {
    // 16 MiB over a 250 kbps return path. At 1.2 s the two leaders
    // were still accelerating. The old rule opened 28 ranges here.
    let mut plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    let samples = [
        [47, 0, 0, 0, 0],
        [47, 15, 0, 0, 0],
        [143, 63, 15, 0, 0],
        [287, 159, 63, 63, 47],
    ];
    for (i, sample) in samples.into_iter().enumerate() {
        let elapsed = Duration::from_millis(300 * (i as u64 + 1));
        let moved = sample.map(|n| n * KIB);
        assert_eq!(plan.classify(moved, elapsed), Decision::Sample);
        plan.previous = [moved[0], moved[1]];
    }
    // Let a genuinely limited path expand once the cold peers catch up.
    assert_eq!(
        plan.classify(
            [352, 256, 144, 128, 128].map(|n| n * KIB),
            Duration::from_millis(1500)
        ),
        Decision::Expand(23)
    );
}

#[test]
fn a_late_warm_peer_or_a_shared_burst_needs_another_sample() {
    let mut plan = Opening::new(&policy(64), 32 * MIB).unwrap();
    let elapsed = Duration::from_millis(900);
    for (previous, sample) in [
        ([112, 32], [368, 208, 32, 32, 32]),
        ([335, 143], [623, 463, 79, 79, 79]),
    ] {
        plan.previous = previous.map(|n| n * KIB);
        assert_eq!(
            plan.classify(sample.map(|n| n * KIB), elapsed),
            Decision::Sample
        );
    }
    plan.previous = [175 * KIB, 95 * KIB];
    let limited = [319, 223, 63, 63, 63].map(|n| n * KIB);
    assert_eq!(plan.classify(limited, elapsed), Decision::Expand(51));
}

#[test]
fn compare_cold_peers_once_they_have_started_moving() {
    let plan = Opening::new(&policy(64), 32 * MIB).unwrap();
    let moved = [111, 95, 15, 15, 0].map(|n| n * KIB);
    assert_eq!(
        plan.classify(moved, Duration::from_millis(600)),
        Decision::Sample
    );
}

#[test]
fn group_progress_prevents_another_round_of_splits_on_a_narrow_uplink() {
    let plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    let elapsed = Duration::from_millis(2100);
    let moved = [912, 400, 192, 160, 64].map(|n| n * KIB);
    assert_eq!(plan.classify(moved, elapsed), Decision::Keep);
    // With much more work left, let idle connections help the slowest peer.
    let large = Opening::new(&policy(64), 64 * MIB).unwrap();
    assert_eq!(large.classify(moved, elapsed), Decision::Reuse);
}

fn group(plan: Opening, p: &Profile) -> (Schedule, Segments) {
    let mut work = opening(p, plan.total, p.parallelism);
    let mut segments = Segments::new(p.min_split);
    let first = work.next().unwrap().interval();
    let confirmed = plan.confirm(&mut work, plan.size == QUICK);
    assert_eq!(confirmed.size(), plan.size);
    let mut ranges =
        std::iter::once(first).chain(std::iter::from_fn(|| work.next().map(|w| w.interval())));
    for (i, moved) in [176, 128, 64, 64, 48, 16, 16, 16]
        .into_iter()
        .take(plan.size)
        .enumerate()
    {
        let range = ranges.next().unwrap();
        let stream = segments.start(range, i == 0);
        stream.request();
        stream.record_written_for_test(range.start + moved * KIB);
    }
    assert!(ranges.next().is_none());
    (work, segments)
}

#[test]
fn a_lone_file_still_gives_new_connections_enough_work_for_a_handshake() {
    // A single remaining file qualifies for the smaller endgame split floor
    // even when almost the entire file is still queued.
    let p = policy(32);
    let mut plan = Opening::new(&p, 16 * MIB).unwrap();
    plan.size = QUICK;
    let (mut work, mut segments) = group(plan, &p);
    segments.set_endgame(true);
    assert_eq!(
        plan.assess(&mut work, &segments, Duration::from_millis(900)),
        Decision::Expand(32)
    );
    let lengths = std::iter::from_fn(|| work.next()).map(|item| {
        let range = item.interval();
        range.end - range.start
    });
    let sizes = lengths.collect::<Vec<_>>();
    assert_eq!(sizes.len(), p.parallelism - QUICK);
    assert!(
        sizes.iter().all(|&size| size >= p.min_split / 3),
        "{sizes:?}"
    );
}

#[test]
fn a_slow_opening_keeps_every_byte_once_across_odd_sizes_and_widths() {
    for width in 32..=64 {
        check_partition(width, width as u64 * MIB / 2, false);
        check_partition(width, width as u64 * MIB / 2, true);
        check_partition(width, width as u64 * MIB + 173, true);
        check_partition(width, u64::MAX, true);
    }
}

fn check_partition(width: usize, total: u64, tail: bool) {
    let p = policy(width);
    for size in [GROUP, QUICK] {
        let plan = Opening {
            size,
            ..Opening::new(&p, total).unwrap()
        };
        check_layout(plan, &p, tail);
    }
}

fn check_layout(mut plan: Opening, p: &Profile, tail: bool) {
    let Opening {
        width, total, size, ..
    } = plan;
    let (mut work, mut segments) = group(plan, p);
    segments.set_endgame(tail);
    let decision = plan.assess(&mut work, &segments, Duration::from_millis(900));
    assert_eq!(decision, Decision::Expand(width));
    let mut ranges: Vec<_> = segments
        .opening(size)
        .unwrap()
        .iter()
        .map(|stream| {
            let start = stream.request().start;
            let end = stream.remaining().end;
            assert!(end > stream.committed());
            assert!(end <= stream.request().end);
            ByteRange { start, end }
        })
        .collect();
    ranges.extend(std::iter::from_fn(|| work.next()).map(|w| w.interval()));
    assert_eq!(ranges.len(), width);
    ranges.sort_by_key(|r| r.start);
    let mut offset = 0;
    for r in ranges {
        assert_eq!(offset, r.start);
        assert!(r.end - r.start >= segments.opening_floor());
        offset = r.end;
    }
    assert_eq!(offset, total);
}

#[test]
fn no_split_may_reopen_a_protected_prefix_or_race_a_closed_stream() {
    let p = policy(64);
    let total = 64 * MIB;
    let (mut work, segments) = group(Opening::new(&p, total).unwrap(), &p);
    let group = segments.opening(GROUP).unwrap();
    let original = group.iter().map(|s| s.request()).collect::<Vec<_>>();
    group[0].record_written_for_test(4 * MIB);
    group[1].prevent_split();
    release(&mut work, &group[0], 32, p.min_split, 384 * KIB, 112 * KIB);
    release(&mut work, &group[1], 14, p.min_split, 320 * KIB, 112 * KIB);
    assert!(work.next().is_none());
    assert_eq!(group[0].remaining().end, original[0].end);
    assert_eq!(group[1].remaining().end, original[1].end);
}

#[test]
fn a_missing_initial_stream_preserves_the_schedule() {
    let p = policy(32);
    let total = 16 * MIB;
    let mut plan = Opening::new(&p, total).unwrap();
    let (mut work, mut segments) = group(plan, &p);
    let first = segments.opening(GROUP).unwrap()[0].clone();
    segments.finish(&first);
    assert_eq!(
        plan.assess(&mut work, &segments, Duration::from_secs(1)),
        Decision::Keep
    );
    assert!(work.next().is_none());
}

#[test]
fn medium_files_keep_five_useful_ranges_while_testing_the_path() {
    let p = policy(16);
    for total in [4 * MIB, 6 * MIB, 8 * MIB - 1] {
        let mut work = opening(&p, total, 16);
        let mut parts: Vec<_> = std::iter::from_fn(|| work.next())
            .map(|item| item.interval())
            .collect();
        assert_eq!(parts.len(), 5);
        assert_eq!(parts[0].end, total / 16 * 7 + (total % 16).min(7));
        assert!(parts.iter().all(|r| r.end - r.start >= p.min_split));
        parts.sort_by_key(|r| r.start);
        assert_eq!(parts[0].start, 0);
        assert!(parts.windows(2).all(|w| w[0].end == w[1].start));
        assert_eq!(parts[4].end, total);
    }
    let mut limited = policy(16);
    limited.min_split = MIB;
    assert!(Opening::new(&limited, 6 * MIB).is_none());
    assert!(Opening::new(&policy(8), 6 * MIB).is_none());
    assert!(Opening::new(&p, 8 * MIB).is_none());
    let mut explicit = policy(16);
    explicit.protocol = DownloadProtocol::Http2;
    assert!(Opening::new(&explicit, 6 * MIB).is_none());
}

#[test]
fn one_cold_outlier_cannot_lock_four_similarly_paced_streams_at_five() {
    let plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    let elapsed = Duration::from_millis(2100);
    for sample in [
        [196384, 98072, 98072, 98072, 0],
        [245536, 98072, 98072, 0, 98073],
        [196384, 196376, 65304, 32536, 98073],
        [212768, 130840, 34412, 98072, 98072],
    ] {
        assert_eq!(plan.classify(sample, elapsed), Decision::Expand(32));
    }
    // This group has already committed over 1/16 of the file. Keeping
    // the opening layout would leave more than half the file on one peer.
    assert_eq!(
        plan.classify([425760, 392984, 212760, 212760, 0], elapsed),
        Decision::Expand(19)
    );
}

#[test]
fn one_healthy_cold_stream_is_not_enough_on_a_shared_link() {
    let plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    for (sample, expected) in [
        ([224, 208, 96, 16, 0], Decision::Reuse),
        ([224, 32, 96, 96, 0], Decision::Reuse),
        ([800, 480, 176, 144, 64], Decision::Keep),
        ([720, 368, 48, 32, 48], Decision::Keep),
    ] {
        assert_eq!(
            plan.classify(sample.map(|n| n * KIB), Duration::from_millis(2100)),
            expected
        );
    }
}

#[test]
fn a_missing_cold_stream_and_a_moving_one_get_different_probe_windows() {
    let plan = Opening::new(&policy(32), 16 * MIB).unwrap();
    let sample = |ms, bytes| {
        plan.classify(
            [212768, 196376, 114456, 114456, bytes],
            Duration::from_millis(ms),
        )
    };
    assert_eq!(sample(1200, 0), Decision::Sample);
    assert_eq!(sample(1500, 0), Decision::Expand(32));
    assert_eq!(sample(1500, 19664), Decision::Sample);
    assert_eq!(sample(2100, 34412), Decision::Expand(32));
}

#[path = "startup/samples.rs"]
mod samples;

#[path = "startup/delayed.rs"]
mod delayed;
