// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_summary_column_keeps_the_reference_width_inside_the_page() {
    assert_eq!(CHECKOUT_SIDE_WIDTH, px(460.));
    assert!(CHECKOUT_SIDE_WIDTH + COLUMN_GAP < CHECKOUT_MAX_WIDTH);
    // The install pill is a full pill, as in the capsule it grew from.
    assert_eq!(ACTION_RADIUS * 2., ACTION_HEIGHT);
}
