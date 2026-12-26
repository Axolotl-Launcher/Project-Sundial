// SPDX-FileCopyrightText: 2026 Axolotl Team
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

#[test]
fn only_one_cancelled_wave_can_reuse_its_split_slots() {
    let budget = Budget::default();
    budget.allow_splits(PRIMARY, 16);
    for _ in 0..12 {
        assert!(budget.take_split(PRIMARY));
    }
    assert_eq!(budget.resumed_slots(PRIMARY), 0);
    budget.pause_splits(ALTERNATE, 100);
    budget.pause_splits(PRIMARY, 8);
    assert_eq!(budget.resumed_slots(PRIMARY), 8);
    assert_eq!(budget.resumed_slots(ALTERNATE), 0);
    for _ in 0..8 {
        assert!(budget.take_split(PRIMARY));
    }
    budget.pause_splits(PRIMARY, 16);
    assert_eq!(budget.resumed_slots(PRIMARY), 0);
    assert!(!budget.take_split(PRIMARY));
    assert!(!budget.take_split(ALTERNATE));
    assert_eq!(budget.remaining(PRIMARY), 11);
}
