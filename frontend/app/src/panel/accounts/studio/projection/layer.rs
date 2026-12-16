// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the textured shell and close the exposed sides of its opaque texels.
use super::{Block, Painter, Point, faces};
use image::RgbaImage;

pub(in super::super) fn draw_overlay(
    surface: &mut impl Painter,
    block: &Block,
    image: &RgbaImage,
    uv: [u32; 2],
) {
    if !surface.begin(block) {
        return;
    }
    let corners = shell(surface, block);
    for (indices, rect) in faces(block.size, uv, false) {
        let rows = occupancy(image, rect);
        if rows == [0; 14] {
            continue;
        }
        let [origin, right, bottom] = indices;
        // Corner bits encode X, Y and Z. The unused axis points through the shell.
        let normal = 7 ^ (origin ^ right) ^ (origin ^ bottom);
        let axis = normal.trailing_zeros() as usize;
        let plane = Plane {
            origin: corners[origin],
            across: step(corners[origin], corners[right], rect[2] as f32),
            down: step(corners[origin], corners[bottom], rect[3] as f32),
            inward: step(corners[origin], corners[origin ^ normal], block.size[axis]),
        };
        extrude(&plane, surface, image, rect, rows);
        surface.face(image, indices.map(|i| corners[i]), rect, false);
    }
}

fn shell(surface: &impl Painter, block: &Block) -> [Point; 8] {
    let scale = match block.size {
        [_, 8., _] => [1.18; 3],
        [8., _, _] => [1.05, 1.035, 1.15],
        _ => [1.15, 1.035, 1.15],
    };
    std::array::from_fn(|index| {
        let corner = block.corner(index, 0.);
        let point = std::array::from_fn(|axis| {
            let center = block.center[axis];
            center + (corner[axis] - center) * scale[axis]
        });
        surface.project(block, point)
    })
}

struct Plane {
    origin: Point,
    across: Point,
    down: Point,
    inward: Point,
}

fn extrude(
    plane: &Plane,
    surface: &mut impl Painter,
    image: &RgbaImage,
    [u, v, width, height]: [u32; 4],
    rows: [u16; 14],
) {
    for y in 0..height {
        let [above, row, below] = [0, 1, 2].map(|i| rows[y as usize + i]);
        let mut boundary = row & !(above & below & (row << 1) & (row >> 1));
        while boundary != 0 {
            let bit = boundary.trailing_zeros();
            let x = bit - 1;
            boundary &= boundary - 1;
            let open = exposed([above, row >> 1, below, row << 1], bit);
            let border = x == 0 || x + 1 == width || y == 0 || y + 1 == height;
            plane.voxel(surface, image, [x, y], [u + x, v + y, 1, 1], open, border);
        }
    }
}

fn exposed(neighbors: [u16; 4], bit: u32) -> [bool; 4] {
    neighbors.map(|mask| mask & (1 << bit) == 0)
}

impl Plane {
    fn voxel(
        &self,
        surface: &mut impl Painter,
        image: &RgbaImage,
        [x, y]: [u32; 2],
        texel: [u32; 4],
        open: [bool; 4],
        border: bool,
    ) {
        let start: Point = std::array::from_fn(|i| {
            self.origin[i] + self.across[i] * x as f32 + self.down[i] * y as f32
        });
        let right = add(start, self.across);
        let bottom = add(start, self.down);
        let end = add(right, self.down);
        // Coplanar walls at face seams must sit behind the atlas surface.
        let ring = [start, right, end, bottom, start].map(|point| {
            let mut inset = point;
            inset[2] -= 0.002;
            inset
        });
        for i in (0..4).filter(|&i| open[i]) {
            let outer = ring[i];
            surface.face(
                image,
                [outer, add(outer, self.inward), ring[i + 1]],
                texel,
                false,
            );
        }
        if border {
            let back = [start, bottom, right].map(|p| add(p, self.inward));
            surface.face(image, back, texel, false);
        }
    }
}

// A one-bit gutter on each edge makes adjacent rows and columns comparable without branches.
fn occupancy(image: &RgbaImage, [u, v, w, h]: [u32; 4]) -> [u16; 14] {
    let mut rows = [0u16; 14];
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
        if image.get_pixel(u + x, v + y)[3] >= super::ALPHA_CUTOFF {
            rows[y as usize + 1] |= 2 << x;
        }
    }
    rows
}

fn step(from: Point, to: Point, count: f32) -> Point {
    std::array::from_fn(|i| (to[i] - from[i]) / count)
}

fn add(point: Point, offset: Point) -> Point {
    std::array::from_fn(|i| point[i] + offset[i])
}
