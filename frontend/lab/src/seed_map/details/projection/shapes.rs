// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Project small boxes in sixteenths of a block into the same depth buffer as the cubes.

use super::{Surface, Vec3};
use axlauncher_core::desktop::seed_map::{Block, structure::BlockShape};

type Corner = [u8; 3];

fn boxes(shape: BlockShape, mut put: impl FnMut(Corner, Corner)) {
    match shape {
        BlockShape::Cube => put([0; 3], [16; 3]),
        BlockShape::LowerSlab => put([0; 3], [16, 8, 16]),
        BlockShape::UpperSlab => put([0, 8, 0], [16; 3]),
        BlockShape::Carpet => put([0; 3], [16, 1, 16]),
        BlockShape::Chain => put([7, 0, 7], [9, 16, 9]),
        BlockShape::Fence(sides) => connected(sides, 2, &[(6, 9), (12, 15)], put),
        BlockShape::Pane(sides) => connected(sides, 1, &[(0, 16)], put),
        BlockShape::Bars(sides) => connected(sides, 1, &[(2, 4), (12, 14)], put),
        BlockShape::Stairs { corners, inverted } => {
            let base = if inverted { 8 } else { 0 };
            put([0, base, 0], [16, base + 8, 16]);
            let quarters = [[8, 0], [8, 8], [0, 8], [0, 0]];
            for i in (0..4).filter(|i| corners & (1 << i) != 0) {
                let [x, z] = quarters[i];
                put([x, 8 - base, z], [x + 8, 16 - base, z + 8]);
            }
        }
    }
}

fn connected(sides: u8, r: u8, rails: &[(u8, u8)], mut put: impl FnMut(Corner, Corner)) {
    put([8 - r, 0, 8 - r], [8 + r, 16, 8 + r]);
    let arms = [
        [7, 0, 9, 8 - r],
        [8 + r, 7, 16, 9],
        [7, 8 + r, 9, 16],
        [0, 7, 8 - r, 9],
    ];
    for i in (0..4).filter(|i| sides & (1 << i) != 0) {
        let [x, z, x1, z1] = arms[i];
        for &(low, high) in rails {
            put([x, low, z], [x1, high, z1]);
        }
    }
}

pub(super) fn paint(
    surface: &mut Surface,
    block: &Block,
    edges: &[Vec3; 3],
    origin: Vec3,
    parts: &mut Vec<(Corner, Corner)>,
) {
    parts.clear();
    boxes(block.shape, |low, high| parts.push((low, high)));
    surface.draw_order(parts);
    for &(low, high) in parts.iter() {
        let start = std::array::from_fn(|i| {
            let delta = (0..3).map(|axis| edges[axis][i] * f32::from(low[axis]));
            origin[i] + delta.sum::<f32>() / 16.
        });
        let sides = std::array::from_fn(|axis| {
            let length = f32::from(high[axis] - low[axis]) / 16.;
            edges[axis].map(|value| value * length)
        });
        surface.paint_box(start, sides, block.color, false);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/details/projection/shapes.rs"]
mod tests;
