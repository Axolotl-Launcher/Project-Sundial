// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_drawer_follows_the_reference_metrics() {
    assert_eq!((DRAWER_WIDTH, DRAWER_RADIUS), (px(478.), px(20.)));
    assert_eq!(COVER_HEIGHT, px(234.));
}

#[test]
fn the_preview_uses_a_subtler_shadow_in_the_light_palette() {
    let dark = crate::rgba(Palette::Dark.colors().menu_shadow_far);
    let light = crate::rgba(Palette::Light.colors().menu_shadow_far);
    assert!(light.a < dark.a);
}
