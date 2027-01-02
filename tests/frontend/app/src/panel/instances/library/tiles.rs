// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DesktopLifecycle, Modifiers, Palette, VisualTestContext, library_window, px, size};
use axlauncher_ui::ActiveTheme;
use gpui::{Quad, ScaledPixels, ScrollDelta, ScrollEvent, point};
use std::time::Duration;

#[test]
fn rounded_instance_covers_scroll_under_the_fixed_filters() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, _, mut window) = library_window(root.path(), &lifecycle);
    app.update(crate::enable_standard_balanced_motion);
    window.simulate_resize(size(px(950.), px(590.)));
    window.update(|w, cx| w.draw(cx).clear(cx));
    let cover = window.debug_bounds("tile-cover:Alpha").unwrap();
    let filters = window.debug_bounds("library-filters").unwrap();
    window.update(|window, _| {
        let scale = window.scale_factor();
        let bounds = cover.scale(scale);
        let layers: Vec<_> = window
            .painted_quads()
            .into_iter()
            .filter(|quad| quad.bounds == bounds)
            .collect();
        let (checked_top, checked_bottom) = checked_cover_corners(&layers, bounds, scale);
        assert!(
            checked_top && checked_bottom,
            "cover corners must be painted"
        );
    });
    window.simulate_event(ScrollEvent {
        position: cover.center(),
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    });
    app.executor().advance_clock(Duration::from_millis(50));
    window.update(|w, cx| w.draw(cx).clear(cx));
    let moving = window.debug_bounds("tile-cover:Alpha").unwrap();
    app.executor().advance_clock(Duration::from_millis(200));
    window.update(|w, cx| w.draw(cx).clear(cx));
    let settled = window.debug_bounds("tile-cover:Alpha").unwrap();
    assert!(cover.top() > moving.top() && moving.top() > settled.top());
    assert_eq!(window.debug_bounds("library-filters"), Some(filters));
    app.quit();
}

fn checked_cover_corners(
    layers: &[Quad],
    bounds: crate::Bounds<ScaledPixels>,
    scale: f32,
) -> (bool, bool) {
    let inset = px(0.5).scale(scale);
    let top_left = point(bounds.left() + inset, bounds.top() + inset);
    let top_right = point(bounds.right() - inset, bounds.top() + inset);
    let bottom_left = point(bounds.left() + inset, bounds.bottom() - inset);
    let bottom_right = point(bounds.right() - inset, bounds.bottom() - inset);
    let mut checked_top = false;
    let mut checked_bottom = false;
    for layer in layers {
        let mask = layer.content_mask.bounds;
        if mask.contains(&top_left) || mask.contains(&top_right) {
            let corners = layer.corner_radii;
            assert_eq!(corners.top_left, px(14.).scale(scale));
            assert_eq!(corners.top_right, corners.top_left);
            assert_eq!(corners.bottom_left, px(4.).scale(scale));
            assert_eq!(corners.bottom_right, corners.bottom_left);
            checked_top = true;
        }
        if mask.contains(&bottom_left) || mask.contains(&bottom_right) {
            let corners = layer.corner_radii;
            assert_eq!(corners.top_left, px(14.).scale(scale));
            assert_eq!(corners.top_right, corners.top_left);
            assert_eq!(corners.bottom_left, px(4.).scale(scale));
            assert_eq!(corners.bottom_right, corners.bottom_left);
            checked_bottom = true;
        }
    }
    (checked_top, checked_bottom)
}

#[test]
fn cover_launch_remains_legible_and_inset_when_the_pointer_moves() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    super::wait_until(&mut window, "account selection", |window| {
        window.update(|_, cx| !view.read(cx).accounts.read(cx).account_selection_pending())
    });
    for palette in [Palette::Light, Palette::Dark] {
        app.update(|cx| palette.apply(cx));
        for width in [640., 1128.] {
            window.simulate_resize(size(px(width), px(900.)));
            window.update(|w, cx| w.draw(cx).clear(cx));
            check_cover_launch(&mut window);
        }
    }
    let launch = window.debug_bounds("tile-play:Alpha").unwrap();
    let mouse = Modifiers::default();
    window.simulate_mouse_move(launch.center(), None, mouse);
    window.simulate_mouse_down(launch.center(), gpui::MouseButton::Left, mouse);
    let active = window.update(|_, cx| cx.theme().secondary_active);
    assert_button_fill(&mut window, active);
    window.simulate_mouse_up(launch.center(), gpui::MouseButton::Left, mouse);
    app.read(|cx| {
        let root = view.read(cx);
        assert_eq!(root.page, super::Page::Instances);
        assert!(root.accounts.read(cx).dialog_step().is_some());
    });
    app.quit();
}

fn check_cover_launch(window: &mut VisualTestContext) {
    let cover = window.debug_bounds("tile-cover:Alpha").unwrap();
    let launch = window.debug_bounds("tile-play:Alpha").unwrap();
    let badge = window.debug_bounds("tile-badge:Alpha").unwrap();
    let mouse = Modifiers::default();
    window.simulate_mouse_move(cover.center(), None, mouse);
    let (idle, hover) = window.update(|_, cx| (cx.theme().secondary, cx.theme().secondary_hover));
    assert_button_fill(window, idle);
    assert_eq!(cover.right() - launch.right(), px(8.));
    assert_eq!(cover.bottom() - launch.bottom(), px(8.));
    assert_eq!(launch.size.height, px(36.));
    assert_eq!(cover.bottom() - badge.top(), px(28.));
    assert!(launch.left() > badge.right());
    window.simulate_mouse_move(launch.center(), None, mouse);
    assert_button_fill(window, hover);
    assert_eq!(window.debug_bounds("tile-play:Alpha"), Some(launch));
    window.simulate_mouse_move(cover.center(), None, mouse);
    assert_button_fill(window, idle);
}

fn assert_button_fill(window: &mut VisualTestContext, expected: gpui::Hsla) {
    window.update(|w, cx| w.draw(cx).clear(cx));
    let bounds = window.debug_bounds("tile-play:Alpha").unwrap();
    window.update(|w, _| {
        let area = bounds.scale(w.scale_factor());
        let painted: Vec<_> = w
            .painted_quads()
            .into_iter()
            .filter(|quad| quad.bounds == area && quad.content_mask.bounds.contains(&area.center()))
            .filter_map(|quad| quad.background.as_solid())
            .collect();
        assert!(
            painted.contains(&expected),
            "{bounds:?}: {painted:?}, expected {expected:?}"
        );
    });
}
