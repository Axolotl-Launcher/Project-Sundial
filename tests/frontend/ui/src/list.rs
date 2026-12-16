// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::px;

#[test]
fn rows_alternate_tiers_and_selection_overrides_the_tier() {
    for palette in [Palette::Dark, Palette::Light] {
        let colors = palette.list_colors();
        assert_eq!(row_fill(colors, 0, false), colors.odd);
        assert_eq!(row_fill(colors, 1, false), colors.even);
        assert_eq!(row_fill(colors, 2, false), colors.odd);
        assert_eq!(row_fill(colors, 1, true), colors.selected);
        assert_ne!(colors.odd, colors.even);
    }
}

#[test]
fn rows_use_blue_gray_surfaces_and_a_distinct_selected_fill() {
    let dark = Palette::Dark.list_colors();
    assert_eq!(
        (dark.odd, dark.even, dark.selected),
        (0x2B3043, 0x303649, 0x44374C)
    );
    let light = Palette::Light.list_colors();
    assert_eq!(
        (light.odd, light.even, light.selected),
        (0xF4F6FA, 0xE7EDF6, 0xF3DFEA)
    );
}

#[test]
fn row_kinds_use_the_design_densities_and_columns() {
    assert_eq!(list::INSTANCE_HEIGHT, px(72.));
    assert_eq!(list::CONTENT_HEIGHT, px(60.));
    assert_eq!(list::RESOURCE_MIN_HEIGHT, px(106.));
    assert_eq!(list::GROUP_HEIGHT, px(48.));
    assert_eq!(art_size(ListRowKind::Instance), px(44.));
    assert_eq!(art_size(ListRowKind::Content), px(40.));
    assert_eq!(art_size(ListRowKind::Resource), px(52.));
    assert_eq!(list::VERSION_COLUMN, px(250.));
    assert_eq!(list::CONTENT_ACTIONS, px(180.));
    assert_eq!(
        list::LOADER_COLUMN + list::GAME_VERSION_COLUMN + list::INSTANCE_ACTIONS,
        px(508.)
    );
}
