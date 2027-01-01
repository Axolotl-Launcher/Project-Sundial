// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{HEIGHT, Projection, WIDTH, axes};
use super::*;
use image::RgbaImage;

fn canvas(axes: [Vec3; 3], reversed: bool) -> Surface {
    Surface {
        projection: Projection {
            axes,
            scale: 64.,
            center: [0.; 3],
        },
        reversed,
        pixels: RgbaImage::new(WIDTH, HEIGHT),
        depth: vec![f32::NEG_INFINITY; (WIDTH * HEIGHT) as usize],
    }
}

fn block(at: [i32; 3], shape: BlockShape, color: [u8; 3]) -> Block {
    Block {
        at,
        shape,
        color,
        part: 0,
    }
}

#[test]
fn reversed_layers_preserve_coplanar_color_priority_and_center_depth() {
    let stair = BlockShape::Stairs {
        corners: 7,
        inverted: false,
    };
    let blocks = [
        block([-1, -1, -1], BlockShape::Cube, [120; 3]),
        block([0; 3], BlockShape::Cube, [238, 0, 0]),
        block([0; 3], BlockShape::Cube, [0, 238, 0]),
        block([-1, 0, 0], stair, [81, 92, 103]),
        block([-1, 0, 0], stair, [4, 54, 84]),
        block([1, 0, 0], BlockShape::Bars(15), [129, 72, 36]),
        block([0, 0, 1], BlockShape::Fence(11), [141, 109, 90]),
        block([0, 1, -1], BlockShape::UpperSlab, [190, 17, 122]),
    ];
    for view in [axes([0.57, 0.6]), axes([0., 0.]), axes([1.1, -0.4]), PLAN] {
        let mut forward = canvas(view, false);
        let mut reverse = canvas(view, true);
        let mut refs = blocks.iter().collect::<Vec<_>>();
        paint(&mut forward, &mut refs);
        paint(&mut reverse, &mut refs);
        assert!(forward.depth.iter().any(|z| z.is_finite()));
        assert!(forward.depth == reverse.depth);
        assert!(forward.pixels == reverse.pixels);
    }
}

const PLAN: [Vec3; 3] = [[1., 0., 0.], [0., 0., 1.], [0., 1., 0.]];

#[test]
fn a_partial_pixel_column_survives_at_both_edges_of_a_sparse_layout() {
    let blocks = [
        block([-5, 0, 0], BlockShape::Cube, [255; 3]),
        block([5, 0, 0], BlockShape::Cube, [255; 3]),
        block([29_999_999, 0, 0], BlockShape::Cube, [50; 3]),
    ];
    let mut refs = blocks.iter().collect::<Vec<_>>();
    assert!(Grid::new(&refs).is_none());
    let mut frame = canvas(PLAN, true);
    frame.projection.center[0] = 63. / 64.;
    paint(&mut frame, &mut refs);
    let row = HEIGHT / 2 + 1;
    let alpha = |x| frame.pixels.get_pixel(x, row)[3];
    assert_eq!(alpha(0), 255);
    assert_eq!(alpha(1), 0);
    assert_eq!(alpha(WIDTH - 1), 255);
    assert_eq!(alpha(WIDTH / 2), 0);
}

#[test]
fn projected_corner_offsets_include_all_eight_corners_at_the_boundary() {
    let frame = canvas(axes([1.75, 0.52]), true);
    let edges = frame.projection.edges([0; 3], [0; 3]);
    for axis in 0..2 {
        let range = visible_origins(&edges, axis);
        let limit = super::super::EXTENT[axis] as f32;
        for mask in 0..8 {
            let offset = (0..3)
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| edges[i][axis])
                .sum::<f32>();
            assert!(range.contains(&-offset));
            assert!(range.contains(&(limit - offset)));
        }
        assert!(!range.contains(&-500.));
        assert!(!range.contains(&(limit + 500.)));
    }
}
