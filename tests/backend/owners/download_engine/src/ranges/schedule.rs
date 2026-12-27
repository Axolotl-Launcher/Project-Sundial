// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_network_spi::FetchError;

#[test]
fn a_retry_covers_only_the_unwritten_part_of_the_current_interval() {
    let mut queue = Schedule::default();
    let mut cooldown = None;
    for (end, limit) in [(10, 25), (50, 50)] {
        let result = CopyResult {
            end,
            limit,
            dispatched: true,
            result: Err(TransferError::Body(FetchError::Retryable(
                "interrupted".into(),
            ))),
        };
        queue
            .completed(
                &Attempts::default(),
                Work::fresh(ByteRange { start: 0, end: 100 }),
                result,
                &mut cooldown,
            )
            .unwrap();
    }
    assert_eq!(queue.unwritten(), 15);
    assert_eq!(
        queue.pending[0].work.interval(),
        ByteRange { start: 10, end: 25 }
    );
    assert!(cooldown.is_none());
}

#[test]
fn a_pause_requeues_only_the_unwritten_part_of_a_shortened_segment() {
    let mut queue = Schedule::default();
    let mut cooldown = None;
    let result = CopyResult {
        end: 10,
        limit: 25,
        dispatched: true,
        result: Err(TransferError::CoolingDown(429)),
    };
    queue
        .completed(
            &Attempts::default(),
            Work::fresh(ByteRange { start: 0, end: 100 }),
            result,
            &mut cooldown,
        )
        .unwrap();
    let resumed = queue.next().unwrap();
    assert_eq!(resumed.interval(), ByteRange { start: 10, end: 25 });
    assert!(resumed.is_recovery());
    assert!(matches!(cooldown, Some(TransferError::CoolingDown(429))));
}

#[test]
fn combining_pending_stripes_preserves_the_in_flight_intervals_and_skips_holes() {
    let mut plan = Schedule::stripes(1003, 32);
    let mut parts: Vec<_> = (0..8).map(|_| plan.next().unwrap().interval()).collect();
    plan.combine_fresh(8);
    assert_eq!(plan.pending.len(), 8);
    while let Some(piece) = plan.next() {
        parts.push(piece.interval());
    }
    parts.sort_by_key(|r| r.start);
    assert_eq!(parts[0].start, 0);
    assert_eq!(parts[15].end, 1003);
    assert!(parts.windows(2).all(|p| p[0].end == p[1].start));

    let mut gaps = Schedule::missing(100, &[[10, 20], [40, 50]]);
    gaps.combine_fresh(1);
    assert_eq!(gaps.pending.len(), 3);
    assert_eq!(gaps.unwritten(), 80);
}

#[test]
fn never_coalesce_delayed_or_retried_work() {
    let mut work = Schedule::stripes(1024, 8);
    work.pending[1].delay = crate::retry::Delay::new(std::time::Duration::from_secs(60));
    work.combine_fresh(2);
    assert_eq!(work.pending.len(), 8);
    work.pending[1].delay = crate::retry::Delay::new(std::time::Duration::ZERO);
    work.pending[1].work.failure = Some(crate::transfer::TransferError::CoolingDown(429));
    work.combine_fresh(2);
    assert_eq!(work.pending.len(), 8);
}

#[test]
fn a_full_length_retry_is_not_a_fresh_download() {
    let mut work = Schedule::missing(1024, &[]);
    assert!(work.untouched(1024));
    assert!(!Schedule::missing(1024, &[[0, 16]]).untouched(1024));
    assert!(!Schedule::missing(1024, &[[42, 99]]).untouched(1024));
    work.pending[0].delay = Delay::new(Duration::from_secs(1));
    assert!(!work.untouched(1024));
    work.pending[0].delay = Delay::new(Duration::ZERO);
    work.pending[0].work.failure = Some(TransferError::CoolingDown(429));
    assert!(!work.untouched(1024));
}

#[test]
fn a_throttle_keeps_one_recovery_and_only_reopens_funded_siblings() {
    let mut work = Schedule::missing(80, &[[0, 5], [20, 25], [40, 45], [60, 65]]);
    for pending in &mut work.pending {
        pending.work.failure = Some(TransferError::CoolingDown(429));
    }
    work.pending[2].work.failure = Some(TransferError::Body(FetchError::Retryable("reset".into())));
    work.resume_siblings(1);
    let recovery: Vec<_> = work.pending.iter().map(|p| p.work.is_recovery()).collect();
    assert_eq!(recovery, [true, false, true, true]);
    assert_eq!(work.unwritten(), 60);
}

#[test]
fn throttle_balances_a_large_gap_without_reopening_completed_prefixes() {
    let done = [
        [0, 1],
        [113, 114],
        [116, 117],
        [119, 120],
        [122, 123],
        [125, 126],
    ];
    let mut work = Schedule::missing(128, &done);
    let left = work.unwritten();
    work.balance_gaps(32, 16, 1);
    assert_eq!(work.unwritten(), left);
    let mut ranges: Vec<_> = std::iter::from_fn(|| work.next())
        .map(|w| w.interval())
        .collect();
    ranges.sort_by_key(|r| r.start);
    // Fourteen full shares of eight plus the five smaller gaps.
    assert_eq!(ranges.len(), 19);
    assert!(ranges.iter().all(|r| r.end - r.start <= 8));
    assert!(ranges.windows(2).all(|w| w[0].end <= w[1].start));
    for [start, end] in done {
        assert!(ranges.iter().all(|r| r.end <= start || r.start >= end));
    }
}

#[test]
fn balancing_respects_split_credits_minimum_size_and_retry_backoff() {
    let mut work = Schedule::missing(128, &[]);
    work.balance_gaps(3, 16, 1);
    assert_eq!(work.pending.len(), 3);
    work.balance_gaps(16, 16, 20);
    let mut lengths: Vec<_> = work
        .pending
        .iter()
        .map(|p| {
            let interval = p.work.interval();
            interval.end - interval.start
        })
        .collect();
    lengths.sort_unstable();
    assert_eq!(lengths, [20, 20, 20, 22, 23, 23]);

    let mut delayed = Schedule::missing(256, &[[120, 128]]);
    delayed.pending[0].delay = Delay::new(Duration::from_secs(60));
    delayed.pending[1].work.failure = Some(TransferError::CoolingDown(429));
    delayed.balance_gaps(32, 16, 1);
    assert_eq!(delayed.pending.len(), 2);
    assert!(delayed.next().unwrap().is_recovery());
    assert!(delayed.next().is_none());
}

#[test]
fn recovery_gives_each_connection_an_equal_share_across_uneven_gaps() {
    let done = [
        [0, 1],
        [29, 30],
        [34, 35],
        [39, 40],
        [44, 45],
        [49, 50],
        [54, 55],
        [59, 60],
    ];
    let mut plan = Schedule::missing(72, &done);
    plan.balance_gaps(32, 8, 1);
    let mut loads = [0; 8];
    while let Some(item) = plan.next() {
        let interval = item.interval();
        *loads.iter_mut().min().unwrap() += interval.end - interval.start;
    }
    assert_eq!(loads, [8; 8]);
}

#[test]
fn charging_a_wave_prefers_the_interval_that_cannot_spend_split_credit() {
    let mut plan = Schedule::missing(24, &[[8, 12], [16, 20]]);
    plan.pending.rotate_left(1);
    for pending in &mut plan.pending {
        pending.work.failure = Some(TransferError::CoolingDown(429));
    }
    plan.resume_siblings(2);
    let recoveries: Vec<_> = std::iter::from_fn(|| plan.next())
        .filter(Work::is_recovery)
        .map(|w| w.interval().start)
        .collect();
    assert_eq!(recoveries, [0]);
}

#[test]
fn recovery_fills_partially_loaded_connections_with_smaller_fragments() {
    let lengths = [778, 778, 778, 588, 586, 578, 578, 578, 489, 382, 111];
    let mut end = 0;
    let done = lengths.map(|length| {
        let start = end;
        end += length + 1;
        [start, start + 1]
    });
    let mut plan = Schedule::missing(end, &done);
    let target = plan.unwritten().div_ceil(8);
    plan.balance_gaps(32, 8, 50);
    let mut loads = [0; 8];
    while let Some(item) = plan.next() {
        let interval = item.interval();
        assert!(interval.end - interval.start >= 50);
        *loads.iter_mut().min().unwrap() += interval.end - interval.start;
    }
    assert_eq!(loads.iter().sum::<u64>(), lengths.iter().sum::<u64>());
    assert!(loads.into_iter().all(|n| n <= target + 50));
}

#[test]
fn a_throttle_joins_unstarted_ranges_to_cancelled_siblings_only_when_ready() {
    let mut plan = Schedule::stripes(80, 8);
    for index in [0, 2, 4, 7] {
        plan.pending[index].work.failure = Some(TransferError::CoolingDown(429));
    }
    plan.pending[4].work.interval.start += 3;
    plan.pending[5].delay = Delay::new(Duration::from_secs(60));
    plan.pending[7].work.failure = Some(TransferError::Body(FetchError::Retryable("reset".into())));
    plan.pending.reverse();
    plan.resume_siblings(2);

    let mut ranges: Vec<_> = std::iter::from_fn(|| plan.next())
        .map(|work| (work.interval.start, work.interval.end, work.is_recovery()))
        .collect();
    ranges.sort_unstable();
    assert_eq!(
        ranges,
        [
            (0, 10, true),
            (10, 40, false),
            (43, 50, false),
            (60, 70, false),
            (70, 80, true)
        ]
    );
    assert_eq!(plan.unwritten(), 10);
}

#[test]
fn a_large_gap_can_top_up_every_lane_after_a_five_request_throttle() {
    let mut end = 0;
    let done = [8816, 2208, 1440, 1232, 1232].map(|length| {
        let start = end;
        end += length + 1;
        [start, start + 1]
    });
    let mut plan = Schedule::missing(end, &done);
    let left = plan.unwritten();
    plan.balance_gaps(9, 5, 512);
    let mut loads = [0; 5];
    while let Some(item) = plan.next() {
        let interval = item.interval();
        let size = interval.end - interval.start;
        assert!(size >= 512);
        assert!(
            done.iter()
                .all(|&[a, b]| interval.end <= a || interval.start >= b)
        );
        *loads.iter_mut().min().unwrap() += size;
    }
    assert_eq!(loads.iter().sum::<u64>(), left);
    assert_eq!(*loads.iter().max().unwrap(), left.div_ceil(5));
}

#[test]
fn a_merged_throttle_keeps_one_charged_prefix_and_reopens_the_other_slots() {
    for begin in [0, 32] {
        let mut plan = Schedule::default();
        for mut item in Schedule::stripes(160, 4).pending {
            item.work.interval.start = item.work.interval.start.max(begin);
            item.work.failure = Some(TransferError::CoolingDown(429));
            plan.requeue(item);
        }
        assert_eq!(plan.pending.len(), 1);
        plan.resume_siblings(4);
        plan.balance_gaps(4, 8, 16);
        let chunk = (160 - begin) / 4;
        for i in 0..4 {
            let work = plan.next().unwrap();
            assert_eq!(work.is_recovery(), i == 0);
            assert_eq!(work.interval.start, begin + i * chunk);
            assert_eq!(work.interval.end, begin + (i + 1) * chunk);
        }
        assert!(plan.next().is_none());
    }
}

#[test]
fn a_single_transport_failure_does_not_gain_fresh_requests() {
    let mut plan = Schedule::stripes(160, 1);
    plan.pending[0].work.failure = Some(TransferError::Body(FetchError::Retryable("reset".into())));
    plan.resume_siblings(4);
    plan.balance_gaps(4, 8, 16);
    assert!(plan.next().unwrap().is_recovery());
    assert!(plan.next().is_none());
}

#[test]
fn requeue_keeps_an_adjacent_transport_retry_separate_from_a_throttle() {
    let mut plan = Schedule::default();
    let mut items = Schedule::stripes(160, 2).pending;
    items[0].work.failure = Some(TransferError::Body(FetchError::Retryable("reset".into())));
    items[0].delay = Delay::new(Duration::from_secs(1));
    items[1].work.failure = Some(TransferError::CoolingDown(429));
    for item in items {
        plan.requeue(item);
    }
    plan.resume_siblings(4);
    plan.balance_gaps(4, 8, 16);
    let ready = plan.next().unwrap();
    assert!(ready.is_recovery());
    assert_eq!(
        ready.interval,
        ByteRange {
            start: 80,
            end: 160
        }
    );
    assert!(plan.next().is_none());
    assert_eq!(plan.unwritten(), 80);
}
