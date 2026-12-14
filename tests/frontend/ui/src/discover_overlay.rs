// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_drawer_follows_the_reference_metrics() {
    assert_eq!((DRAWER_WIDTH, DRAWER_RADIUS), (px(478.), px(21.)));
    assert_eq!(COVER_HEIGHT, px(234.));
}

#[test]
fn floating_shadows_are_tuned_per_palette() {
    assert_ne!(DARK.far, LIGHT.far);
    assert_ne!(DARK.near, LIGHT.near);
}
