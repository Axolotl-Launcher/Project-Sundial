// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{VisualTestContext, click, element_bounds, point, position, px, with_shell};

#[test]
fn backdrop_reaches_the_title_and_all_navigation_layouts_but_not_the_page() -> gpui::Result<()> {
    let version = axlauncher_core::desktop::settings::SettingsClient::os_version();
    let supported = cfg!(target_os = "macos")
        || cfg!(windows)
            && version
                .as_deref()
                .and_then(|v| v.rsplit('.').next())
                .and_then(|v| v.parse::<u32>().ok())
                .is_some_and(|v| v >= 22621);
    with_shell(|_, window, _| {
        position(window, false);
        for _ in 0..2 {
            assert_shell_fills(window, !supported, !supported);
            assert_eq!(tile_is_opaque(window, "navigate-home"), !supported);
            assert!(tile_is_opaque(window, "navigate-settings"));
            click(window, "navigation-labels");
        }
        position(window, true);
        assert_shell_fills(window, !supported, true);
        click(window, "navigation-separate");
        assert_shell_fills(window, !supported, true);
        assert_eq!(opaque_at(window, 2., 48.), !supported);
    })
}

fn tile_is_opaque(window: &mut VisualTestContext, id: &'static str) -> bool {
    let tile = element_bounds(window, id);
    opaque_at(window, f32::from(tile.left()) + 8., tile.center().y.into())
}

fn assert_shell_fills(window: &mut VisualTestContext, title: bool, left: bool) {
    assert_eq!(opaque_at(window, 2., 2.), title);
    assert_eq!(opaque_at(window, 2., 140.), left);
    assert!(opaque_at(window, 1100., 740.));
}

fn opaque_at(window: &mut VisualTestContext, x: f32, y: f32) -> bool {
    window.update(|w, _| {
        let sample = point(px(x), px(y)).scale(w.scale_factor());
        w.painted_quads().into_iter().any(|quad| {
            quad.bounds.contains(&sample)
                && quad.content_mask.bounds.contains(&sample)
                && quad
                    .background
                    .as_solid()
                    .is_some_and(|color| color.a == 1.)
        })
    })
}
