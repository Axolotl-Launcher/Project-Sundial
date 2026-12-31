// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::colors::DyeColor;
use crate::design::BannerDesign;

#[test]
fn history_steps_back_and_forward_and_drops_old_snapshots() {
    let mut history = DesignHistory::default();
    assert!(!history.can_undo() && !history.can_redo());
    let first = BannerDesign::new(DyeColor::White);
    let second = BannerDesign::new(DyeColor::Red);
    history.record(first.clone());
    assert_eq!(history.undo(second.clone()), Some(first.clone()));
    assert!(history.can_redo());
    assert_eq!(history.redo(first), Some(second.clone()));
    history.record(second.clone());
    assert!(!history.can_redo());
    assert_eq!(history.undo(second.clone()), Some(second));

    let mut bounded = DesignHistory::default();
    for index in 0..=(MAX_HISTORY as u8) {
        bounded.record(BannerDesign::new(if index % 2 == 0 {
            DyeColor::White
        } else {
            DyeColor::Black
        }));
    }
    assert_eq!(bounded.past.len(), MAX_HISTORY);
}
