// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
            assert_shell_fills(window, !supported);
            assert_eq!(tile_is_opaque(window, "navigate-home"), !supported);
            assert_eq!(tile_is_opaque(window, "navigate-settings"), !supported);
            click(window, "navigation-labels");
        }
        position(window, true);
        assert_shell_fills(window, !supported);
        click(window, "navigation-labels");
        assert_shell_fills(window, !supported);
    })
}

fn tile_is_opaque(window: &mut VisualTestContext, id: &'static str) -> bool {
    let tile = element_bounds(window, id);
    opaque_at(window, f32::from(tile.left()) + 8., tile.center().y.into())
}

fn assert_shell_fills(window: &mut VisualTestContext, opaque: bool) {
    for (x, y) in [(100., 2.), (2., 140.), (1126., 140.), (560., 758.)] {
        assert_eq!(opaque_at(window, x, y), opaque, "chrome at {x}, {y}");
    }
    for (x, y) in [(84., 140.), (1120., 140.), (560., 752.)] {
        assert!(opaque_at(window, x, y), "content at {x}, {y}");
    }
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

#[test]
fn the_window_material_frames_both_navigation_positions_in_both_themes() -> gpui::Result<()> {
    with_shell(|app, window, view| {
        for (palette, width, height) in [(Palette::Dark, 1128., 760.), (Palette::Light, 720., 560.)]
        {
            app.update(|cx| palette.apply(cx));
            window.simulate_resize(size(px(width), px(height)));
            position(window, true);
            check_pages(window, view, px(6.));
            position(window, false);
            check_pages(window, view, px(72.));
            click(window, "navigation-labels");
            check_pages(window, view, px(56.));
            click(window, "navigation-labels");
        }
    })
}

fn check_pages(window: &mut VisualTestContext, view: &Entity<RootView>, left: Pixels) {
    for page in super::super::PRIMARY.into_iter().chain([Page::Settings]) {
        view.update(window, |root, cx| {
            root.page = page;
            cx.notify();
        });
        draw(window);
        super::super::layout::assert_page_frame(window, left, page);
        window.update(|w, cx| {
            let layout = PageLayout::new(w, cx);
            let width = layout.content_width() + layout.inset() * 2.;
            assert_eq!(width, w.viewport_size().width - left - px(6.), "{page:?}");
        });
    }
}

#[test]
fn page_measurements_match_the_cover_inside_client_and_tiled_frames() -> gpui::Result<()> {
    with_shell(|_, window, _| {
        for (top, leading) in [(true, px(6.)), (false, px(72.))] {
            position(window, top);
            click(window, "navigate-home");
            for_each_decoration(window, |w, _| check_cover_geometry(w, leading));
            window.simulate_resize(size(px(720.), px(518.)));
            draw(window);
            check_cover_geometry(window, leading);
            click(window, "navigate-settings");
        }
    })
}

fn check_cover_geometry(window: &mut VisualTestContext, leading: Pixels) {
    let cover = bounds(window, "home-welcome-cover");
    let title = bounds(window, "shell-title-bar");
    assert_eq!(cover, bounds(window, "shell-page"));
    assert_eq!(cover.top(), title.bottom());
    assert_eq!(cover.left(), title.left() + leading);
    assert_eq!(cover.right(), title.right() - px(6.));
    window.update(|w, cx| {
        let layout = PageLayout::new(w, cx);
        assert_eq!(
            layout.content_width() + layout.inset() * 2.,
            cover.size.width
        );
    });
}
