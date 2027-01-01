// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn dashes_stay_inside_the_view_for_world_spanning_measurements() {
    let camera = Camera {
        scale: 0.0625,
        bounds: Bounds::new(point(px(65.), px(210.)), size(px(960.), px(410.))),
        ..Camera::default()
    };
    let center = camera.bounds.center();
    let border = 30_000_000;
    let a = [-border, 0];
    let b = [border, 0];
    let cut = [point(px(65.), center.y), point(px(1025.), center.y)];
    assert_eq!(visible_segment(camera, [a, b]), Some(cut));
    assert_eq!(visible_segment(camera, [b, a]), Some([cut[1], cut[0]]));
    assert_eq!(visible_segment(camera, [a, a]), None);
    assert_eq!(visible_segment(camera, [[-1000, 20], [1000, 20]]), None);
}

#[test]
fn the_grid_always_uses_whole_chunks_and_leaves_at_least_sixteen_pixels() {
    for scale in [0.0625, 0.75, 1., 1.01, 2., 3.7, 4., 16., 23., 128., 256.] {
        let step = grid_step(scale);
        assert_eq!(step % 16, 0);
        assert!(f64::from(step) / scale >= 16.);
        assert!(step == 16 || f64::from(step) / scale < 32.);
        assert_eq!(grid_opacity(0, step, scale), 1.);
    }
}

#[test]
fn alternating_lines_fade_at_the_same_positions_on_either_side_of_zero() {
    for sign in [-1, 1] {
        assert_eq!(grid_opacity(16 * sign, 16, 0.5), 1.);
        assert_eq!(grid_opacity(16 * sign, 16, 0.8), 0.5);
        assert_eq!(grid_opacity(16 * sign, 16, 1.), 0.);
        assert_eq!(grid_opacity(32 * sign, 16, 1.), 1.);
        assert_eq!(grid_opacity(32 * sign, 32, 1.01), 1.);
    }
}
