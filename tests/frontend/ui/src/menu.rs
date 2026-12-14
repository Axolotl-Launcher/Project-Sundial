// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Palette, px, rgba, tokens};

#[test]
fn menu_elevation_uses_outer_shadows_in_both_palettes() {
    for (palette, far, near) in [
        (Palette::Dark, 0x080B1852, 0x080B1838),
        (Palette::Light, 0x202D4829, 0x202D481A),
    ] {
        let shadows = palette.colors().menu_elevation();
        assert_eq!(shadows.len(), 2);
        assert!(shadows.iter().all(|shadow| !shadow.inset));
        assert_eq!(shadows[0].color, rgba(far).into());
        assert_eq!(shadows[1].color, rgba(near).into());
        assert_eq!(shadows[0].blur_radius, px(16.));
        assert_eq!(shadows[1].blur_radius, px(3.));
    }
}

#[test]
fn menus_share_the_compact_spacing_scale() {
    assert_eq!(tokens::POPUP_RADIUS, px(12.));
    assert_eq!(tokens::MENU_WIDTH, px(224.));
    assert_eq!(tokens::MENU_FILTER_WIDTH, px(248.));
    assert_eq!(tokens::MENU_PICKER_WIDTH, px(288.));
    assert_eq!(tokens::MENU_PADDING, px(6.));
    assert_eq!(tokens::MENU_ITEM_HEIGHT, px(34.));
    assert_eq!(tokens::MENU_PICKER_ROW_HEIGHT, px(48.));
    assert_eq!(tokens::MENU_ITEM_RADIUS, px(8.));
    assert_eq!(tokens::MENU_ITEM_INSET, px(10.));
    assert_eq!(tokens::MENU_SECTION_HEIGHT, px(26.));
}
