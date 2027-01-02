// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{point, px, size};

#[test]
fn the_map_pin_and_toolbar_stay_outside_the_popup() {
    for (w, h, toolbar) in [
        (298., 160., false),
        (448., 278., true),
        (720., 380., true),
        (950., 700., true),
    ] {
        for i in 0..=100 {
            let x = w * (i % 10) as f32 / 9.;
            let y = h * (i / 10) as f32 / 10.;
            let pos = place(point(px(x), px(y)), size(px(w), px(h)), toolbar);
            check_position(&pos, x, y, w, h, toolbar);
        }
    }
}

fn check_position(pos: &Placement, x: f32, y: f32, w: f32, h: f32, toolbar: bool) {
    let top = if pos.above {
        h - pos.offset - pos.max_height
    } else {
        pos.offset
    };
    let right = pos.left + pos.width;
    let bottom = top + pos.max_height;
    let limit = h - if toolbar { TOOLBAR } else { MARGIN };
    assert!(top >= MARGIN - 0.01 && bottom <= limit + 0.01);
    assert!(pos.left >= MARGIN && right <= w - MARGIN + 0.01);
    assert!(pos.max_height >= 48.);
    assert!(x < pos.left || x > right || y < top || y > bottom);
}

#[test]
fn each_signed_position_has_a_separate_animation() {
    let id = |at| pin_id("test-map-pin", at);
    assert_ne!(id([-1, 0]), id([0, -1]));
    assert_ne!(id([-1, -2]), id([1, -2]));
    assert_ne!(id([30_000_000, -30_000_000]), id([-30_000_000, 30_000_000]));
}
