// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DiscardReason, discard_count, discard_counts, discard_expected};

#[test]
fn ok_result_is_not_counted() {
    let before = discard_count(DiscardReason::ReceiverGone);
    discard_expected::<(), &str>(Ok(()), DiscardReason::ReceiverGone);
    assert_eq!(discard_count(DiscardReason::ReceiverGone), before);
}

#[test]
fn err_result_is_counted_under_its_reason_only() {
    let before = discard_count(DiscardReason::EntityGone);
    let other_before = discard_count(DiscardReason::BestEffortCleanup);
    discard_expected::<(), &str>(Err("entity dropped"), DiscardReason::EntityGone);
    assert_eq!(discard_count(DiscardReason::EntityGone), before + 1);
    assert_eq!(
        discard_count(DiscardReason::BestEffortCleanup),
        other_before
    );
}

#[test]
fn every_reason_has_a_unique_code_and_a_count_slot() {
    let mut codes: Vec<&str> = DiscardReason::ALL
        .iter()
        .map(|reason| reason.code())
        .collect();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), DiscardReason::ALL.len());
    assert_eq!(discard_counts().len(), DiscardReason::ALL.len());
    for (reason, _count) in discard_counts() {
        assert!(DiscardReason::ALL.contains(&reason));
    }
}
