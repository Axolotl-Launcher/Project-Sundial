// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cull internal faces and shade the exposed corners after slicing. A one-cell
//! border keeps neighbor lookups local, even at the world's coordinate limit.

use super::{Surface, Vec3, face, face_origin};
use axlauncher_core::desktop::seed_map::{Block, structure::BlockShape};

const GRID_LIMIT: usize = 8 * 1024 * 1024;
const AXES: [(usize, usize, usize, f32); 3] = [(0, 1, 2, 0.82), (1, 2, 0, 1.), (2, 0, 1, 0.65)];

struct Grid {
    origin: [i32; 3],
    steps: [i32; 3],
    cells: Vec<u8>,
}

impl Grid {
    fn new(blocks: &[&Block]) -> Option<Self> {
        let mut min = blocks.first()?.at;
        let mut max = min;
        for block in blocks {
            min = std::array::from_fn(|i| min[i].min(block.at[i]));
            max = std::array::from_fn(|i| max[i].max(block.at[i]));
        }
        let [width, height, depth]: [i32; 3] = std::array::from_fn(|i| max[i] - min[i] + 3);
        let plane = width.checked_mul(depth)?;
        let volume = usize::try_from(plane.checked_mul(height)?).ok()?;
        if volume > GRID_LIMIT {
            return None;
        }
        let mut grid = Self {
            cells: vec![0; volume],
            origin: min.map(|v| v - 1),
            steps: [1, plane, width],
        };
        // A fence or stair leaves part of its neighbor visible.
        for block in blocks
            .iter()
            .filter(|block| block.shape == BlockShape::Cube)
        {
            let index = grid.index(block.at);
            grid.cells[index as usize] = 1;
        }
        Some(grid)
    }

    fn index(&self, at: [i32; 3]) -> i32 {
        (0..3)
            .map(|i| (at[i] - self.origin[i]) * self.steps[i])
            .sum()
    }

    fn occupied(&self, index: i32) -> bool {
        self.cells[index as usize] != 0
    }

    fn corners(&self, neighbor: i32, u: usize, v: usize) -> [f32; 4] {
        let (u, v) = (self.steps[u], self.steps[v]);
        let corner = |a, b| {
            let sides = self.cells[(neighbor + a) as usize] + self.cells[(neighbor + b) as usize];
            let diagonal = self.cells[(neighbor + a + b) as usize];
            corner_light(sides, diagonal)
        };
        [corner(-u, -v), corner(u, -v), corner(-u, v), corner(u, v)]
    }

    fn tint(&self, block: &Block, index: i32) -> f32 {
        if !self.occupied(index + 1) && !self.occupied(index + self.steps[2]) {
            return 1.;
        }
        // A stable variation keeps adjacent equal-colored blocks legible while orbiting.
        let [x, y, z] = block.at.map(|n| n as u32);
        let mixed = x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663) ^ z.wrapping_mul(83492791);
        0.93 + (mixed % 15) as f32 * 0.01
    }

    fn neighbor(&self, index: i32, normal: usize, direction: f32) -> i32 {
        index + self.steps[normal] * direction.signum() as i32
    }
}

/// Projected offsets of the eight corners are sums of subsets of the three
/// edges. One conservative range per axis works for every block in the frame.
fn visible_origins(edges: &[Vec3; 3], axis: usize) -> std::ops::RangeInclusive<f32> {
    let high = edges.iter().map(|p| p[axis].max(0.)).sum::<f32>();
    let low = edges.iter().map(|p| p[axis].min(0.)).sum::<f32>();
    (-high - 1.)..=(super::EXTENT[axis] as f32 - low + 1.)
}

pub(super) fn paint(surface: &mut Surface, blocks: &mut [&Block]) {
    // Keep offscreen neighbors in the grid for culling and corner lighting.
    let grid = Grid::new(blocks);
    let edges = surface.projection.edges([0; 3], [0; 3]);
    let x = visible_origins(&edges, 0);
    let y = visible_origins(&edges, 1);
    let mut parts = Vec::new();
    surface.draw_order(blocks);
    for block in blocks.iter() {
        let origin = surface.projection.project_offset(block.at, 0.);
        if !x.contains(&origin[0]) || !y.contains(&origin[1]) {
            continue;
        }
        if block.shape != BlockShape::Cube {
            super::shapes::paint(surface, block, &edges, origin, &mut parts);
        } else if let Some(grid) = &grid {
            paint_block(surface, grid, &edges, block, origin);
        } else {
            surface.paint_box(origin, edges, block.color, false);
        }
    }
}

fn corner_light(sides: u8, diagonal: u8) -> f32 {
    let occlusion = if sides == 2 { 3 } else { sides + diagonal };
    1. - 0.135 * f32::from(occlusion)
}

fn paint_block(surface: &mut Surface, grid: &Grid, edges: &[Vec3; 3], block: &Block, origin: Vec3) {
    let index = grid.index(block.at);
    let tint = grid.tint(block, index);
    let mut axes = AXES;
    surface.draw_order(&mut axes);
    for (normal, u, v, shade) in axes {
        let dir = edges[normal];
        let neighbor = grid.neighbor(index, normal, dir[2]);
        if dir[2].abs() < 0.0001 || grid.occupied(neighbor) {
            continue;
        }
        let start = face_origin(origin, dir);
        let ink = block.color.map(|c| (f32::from(c) * shade * tint) as u8);
        let corners = grid.corners(neighbor, u, v);
        face(
            surface,
            start,
            edges[u],
            edges[v],
            ink,
            false,
            Some(corners),
        );
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/details/projection/voxels.rs"]
mod tests;
