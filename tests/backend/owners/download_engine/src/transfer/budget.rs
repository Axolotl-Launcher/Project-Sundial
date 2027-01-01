// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Budget;
use crate::retry_tests::{ALTERNATE, PRIMARY};

#[test]
fn initial_splits_never_replenish_retries_or_credits_across_origins() {
    let budget = Budget::default();
    let before = budget.remaining(PRIMARY);
    budget.allow_splits(PRIMARY, 64);
    assert!(!budget.take_split(ALTERNATE));
    for _ in 0..63 {
        assert!(budget.take_split(PRIMARY));
    }
    budget.allow_splits(PRIMARY, 64);
    budget.allow_splits(ALTERNATE, 64);
    assert!(!budget.take_split(PRIMARY));
    assert!(!budget.take_split(ALTERNATE));
    assert_eq!(budget.remaining(PRIMARY), before);
    for _ in 0..before {
        assert!(budget.reserve(PRIMARY));
    }
    assert!(!budget.reserve(PRIMARY));
    budget.begin_rescue();
    assert!(budget.reserve(PRIMARY));
    assert!(!budget.reserve(PRIMARY));
}

#[tokio::test]
async fn only_the_last_outstanding_ranges_can_use_the_reserved_hedges() {
    let budget = Budget::default();
    budget.allow_splits(PRIMARY, 64);
    for _ in 0..4 {
        *budget.try_hedge(true).unwrap() += 1;
    }
    budget.update_tail(3, false);
    assert!(budget.reserve_for_tail());
    assert!(budget.try_hedge(true).is_none());
    let mut waiting = std::pin::pin!(budget.wait_for_tail());
    assert!(futures::poll!(&mut waiting).is_pending());
    budget.update_tail(5, true);
    assert!(futures::poll!(&mut waiting).is_pending());
    budget.update_tail(3, true);
    waiting.await;
    for _ in 0..4 {
        *budget.try_hedge(true).unwrap() += 1;
    }
    assert!(budget.try_hedge(true).is_none());
    assert!(!budget.reserve_for_tail());
    budget.update_tail(0, true);
    assert!(!budget.closing());
}

#[test]
fn whole_files_still_allow_one_active_race_and_two_launches() {
    let budget = Budget::default();
    for _ in 0..2 {
        let mut race = budget.try_hedge(false).unwrap();
        *race += 1;
        assert!(budget.try_hedge(false).is_none());
    }
    assert!(budget.try_hedge(false).is_none());
}

#[test]
fn cancelled_waves_have_a_finite_decreasing_allowance() {
    let budget = Budget::default();
    budget.allow_splits(PRIMARY, 16);
    for _ in 0..12 {
        assert!(budget.take_split(PRIMARY));
    }
    assert_eq!(budget.resumed_slots(PRIMARY), 0);
    budget.pause_splits(ALTERNATE, 100);
    assert!(!budget.interrupted(PRIMARY));
    let remaining = budget.remaining(PRIMARY);
    for (siblings, expected) in [(8, 11), (16, 7), (16, 3), (16, 1), (16, 0)] {
        budget.pause_splits(PRIMARY, siblings);
        assert_eq!(budget.resumed_slots(PRIMARY), expected);
        assert_eq!(budget.resumed_slots(ALTERNATE), 0);
        assert_eq!(budget.remaining(PRIMARY), remaining);
        for _ in 0..expected {
            assert!(budget.take_split(PRIMARY));
        }
        assert!(!budget.take_split(PRIMARY));
        assert!(budget.interrupted(PRIMARY));
        assert!(!budget.interrupted(ALTERNATE));
    }
    assert!(!budget.take_split(ALTERNATE));
    assert_eq!(budget.remaining(PRIMARY), 11);
}

#[test]
fn cancelled_siblings_never_raise_split_capacity_above_the_original_width() {
    let budget = Budget::default();
    budget.allow_splits(PRIMARY, 64);
    assert!(budget.take_split(PRIMARY));
    budget.pause_splits(PRIMARY, usize::MAX);
    assert_eq!(budget.resumed_slots(PRIMARY), 63);
    assert_eq!(budget.remaining(PRIMARY), 11);
}

#[test]
fn a_second_throttle_can_restore_all_siblings_without_capping_a_fresh_source() {
    let budget = Budget::default();
    for width in [8, 13, 32, 64] {
        assert_eq!(budget.recoverable_width(PRIMARY, width), width);
    }
    budget.allow_splits(PRIMARY, 32);
    budget.pause_splits(PRIMARY, 31);
    assert_eq!(budget.recoverable_width(PRIMARY, 12), 12);
    assert_eq!(budget.recoverable_width(PRIMARY, 31), 16);
    assert_eq!(budget.recoverable_width(ALTERNATE, 31), 31);
    budget.pause_splits(PRIMARY, 15);
    assert_eq!(budget.recoverable_width(PRIMARY, 15), 8);
}
