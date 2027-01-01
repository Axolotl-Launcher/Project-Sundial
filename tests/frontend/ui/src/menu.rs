// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{Palette, px, rgba, tokens};

#[test]
fn menu_elevation_uses_outer_shadows_in_both_palettes() {
    for (palette, far, near) in [
        (Palette::Dark, 0x00000055, 0x00000033),
        (Palette::Light, 0x141C2524, 0x141C2514),
    ] {
        let shadows = palette.colors().menu_elevation();
        assert_eq!(shadows.len(), 2);
        assert!(shadows.iter().all(|shadow| !shadow.inset));
        assert_eq!(shadows[0].color, rgba(far).into());
        assert_eq!(shadows[1].color, rgba(near).into());
        assert_eq!(shadows[0].blur_radius, px(20.));
        assert_eq!(shadows[1].blur_radius, px(3.));
    }
}

#[test]
fn menus_share_the_compact_spacing_scale() {
    assert_eq!(tokens::POPUP_RADIUS, px(14.));
    assert_eq!(tokens::MENU_WIDTH, px(224.));
    assert_eq!(tokens::MENU_FILTER_WIDTH, px(248.));
    assert_eq!(tokens::MENU_PICKER_WIDTH, px(288.));
    assert_eq!(tokens::MENU_PADDING, px(6.));
    assert_eq!(tokens::MENU_ITEM_HEIGHT, px(34.));
    assert_eq!(tokens::MENU_PICKER_ROW_HEIGHT, px(56.));
    assert_eq!(tokens::MENU_ITEM_RADIUS, px(8.));
    assert_eq!(tokens::MENU_ITEM_INSET, px(10.));
    assert_eq!(tokens::MENU_SECTION_HEIGHT, px(26.));
}

#[cfg(feature = "test-support")]
#[test]
fn a_long_version_menu_keeps_the_checked_row_and_search_visible() -> crate::kit::Result<()> {
    use crate::{AppContext, Role, WindowOptions, accessibility_snapshots, kit};
    use kit::{TestAppContext, VisualTestContext};

    let app = TestAppContext::single();
    let (handle, _) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| version_menu(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for _ in 0..4 {
        window.update(|window, cx| window.draw(cx).clear(cx));
    }
    window.update(|window, _| {
        let nodes = accessibility_snapshots(window);
        let mut rows = nodes
            .iter()
            .filter(|node| node.role() == Some(Role::MenuItem));
        let input = nodes
            .iter()
            .find(|node| node.role() == Some(Role::TextInput))
            .expect("search");
        assert!(input.visible());
        let checked = rows
            .clone()
            .find(|node| node.label() == Some("Release 16"))
            .expect("checked release");
        assert!(checked.visible());
        assert!(checked.bounds().top() > input.bounds().bottom());
        assert!(rows.all(|node| node.bounds().size.height >= tokens::MENU_PICKER_ROW_HEIGHT));
    });
    app.quit();
    Ok(())
}

#[cfg(feature = "test-support")]
fn version_menu(
    window: &mut crate::Window,
    cx: &mut crate::Context<'_, super::QuietMenu>,
) -> super::QuietMenu {
    let menu = super::QuietMenu::new(cx)
        .searchable("Search versions", window, cx)
        .scrollable(true)
        .max_h(px(360.));
    (0..25).fold(menu, |menu, index| {
        menu.item(
            super::QuietMenuItem::new(format!("Release {index}"))
                .subtitle("Release · 1.12.2 · Forge")
                .checked(index == 16),
        )
    })
}
