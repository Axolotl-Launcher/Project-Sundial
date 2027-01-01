// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn modifiers_toggle_replace_and_extend_only_visible_rows() {
    let visible = [0, 1, 3, 4, 5];
    let mut selection = Selection::default();
    let ctrl = Modifiers {
        control: true,
        ..Default::default()
    };
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    selection.click(5, &visible, Modifiers::default());
    selection.click(1, &visible, ctrl);
    assert_eq!(selection.rows, BTreeSet::from([1, 5]));
    selection.click(1, &visible, ctrl);
    assert_eq!(selection.rows, BTreeSet::from([5]));
    selection.click(
        3,
        &visible,
        Modifiers {
            shift: true,
            ..ctrl
        },
    );
    assert_eq!(selection.rows, BTreeSet::from([1, 3, 5]));
    selection.click(0, &visible, shift);
    assert_eq!(selection.rows, BTreeSet::from([0, 1]));
    selection.click(4, &visible, Modifiers::default());
    assert_eq!(selection.rows, BTreeSet::from([4]));
}
