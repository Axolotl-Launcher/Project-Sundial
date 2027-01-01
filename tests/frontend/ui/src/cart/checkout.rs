// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_summary_column_keeps_the_reference_width_inside_the_page() {
    assert_eq!(CHECKOUT_SIDE_WIDTH, px(460.));
    assert!(CHECKOUT_SIDE_WIDTH + COLUMN_GAP < CHECKOUT_MAX_WIDTH);
    assert_eq!(ACTION_RADIUS * 2., ACTION_HEIGHT);
}
