// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DesktopLifecycle, library_window, px, size};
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
            assert_eq!(corners.bottom_left, px(0.).scale(scale));
            assert_eq!(corners.bottom_right, corners.bottom_left);
            checked_top = true;
        }
        if mask.contains(&bottom_left) || mask.contains(&bottom_right) {
            let corners = layer.corner_radii;
            assert_eq!(corners.top_left, px(14.).scale(scale));
            assert_eq!(corners.top_right, corners.top_left);
            assert_eq!(corners.bottom_left, px(0.).scale(scale));
            assert_eq!(corners.bottom_right, corners.bottom_left);
            checked_bottom = true;
        }
    }
    (checked_top, checked_bottom)
}
