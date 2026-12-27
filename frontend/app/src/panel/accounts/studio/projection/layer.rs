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
    let size = block.size.map(|value| value as usize);
    let mut cells = vec![Cell::default(); size.iter().product()];
    let corners = shell(surface, block);
    let atlas = faces(block.size, uv, false);
    for (indices, rect, flip_v) in atlas {
        if record(&mut cells, size, image, indices, rect, flip_v) {
            surface.face(image, indices.map(|i| corners[i]), rect, false, flip_v);
        }
    }
    let grid = Grid {
        size,
        cells,
        corners,
    };
    for (indices, _, _) in atlas {
        grid.close_gaps(surface, image, indices);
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

// Two or three atlas faces can describe the same edge voxel. Each owns its
// outward color, while a missing wall borrows the first opaque texel.
#[derive(Clone, Copy, Default)]
struct Cell {
    painted: u8,
    texel: [u32; 2],
}

type Position = [usize; 3];

fn index([x, y, z]: Position, [width, height, _]: Position) -> usize {
    (z * height + y) * width + x
}

fn axes([origin, right, bottom]: Position) -> Position {
    let across = origin ^ right;
    let down = origin ^ bottom;
    [across, down, 7 ^ across ^ down].map(|bit| bit.trailing_zeros() as usize)
}

fn side(origin: usize, axis: usize) -> usize {
    2 * axis + ((origin >> axis) & 1)
}

fn orient(at: Position, origin: usize, size: Position) -> Position {
    std::array::from_fn(|axis| {
        if origin & (1 << axis) == 0 {
            at[axis]
        } else {
            size[axis] - 1 - at[axis]
        }
    })
}

fn record(
    cells: &mut [Cell],
    size: Position,
    image: &RgbaImage,
    indices: Position,
    [u, v, width, height]: [u32; 4],
    flip_v: bool,
) -> bool {
    let [across, down, normal] = axes(indices);
    let origin = indices[0];
    let mut painted = false;
    for (x, y) in (0..width).flat_map(|x| (0..height).map(move |y| (x, y))) {
        let row = if flip_v { height - 1 - y } else { y };
        if image.get_pixel(u + x, v + row)[3] < super::ALPHA_CUTOFF {
            continue;
        }
        let mut at = [0; 3];
        at[across] = x as usize;
        at[down] = y as usize;
        let at = orient(at, origin, size);
        let cell = &mut cells[index(at, size)];
        if cell.painted == 0 {
            cell.texel = [u + x, v + row];
        }
        cell.painted |= 1 << side(origin, normal);
        painted = true;
    }
    painted
}

struct Grid {
    size: Position,
    cells: Vec<Cell>,
    corners: [Point; 8],
}

impl Grid {
    fn close_gaps(&self, surface: &mut impl Painter, image: &RgbaImage, indices: Position) {
        let normal = axes(indices)[2];
        let direction = side(indices[0], normal);
        let [width, height, _] = self.size;
        let walls = self
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| cell.painted != 0 && cell.painted & (1 << direction) == 0)
            .map(|(id, cell)| {
                (
                    [id % width, id / width % height, id / (width * height)],
                    cell,
                )
            })
            .filter(|(at, _)| !self.occluded(*at, normal, direction % 2 == 1));
        for (at, cell) in walls {
            let points = indices.map(|corner| self.point(at, corner));
            let [u, v] = cell.texel;
            surface.face(image, points, [u, v, 1, 1], false, false);
        }
    }

    fn occluded(&self, mut at: Position, axis: usize, positive: bool) -> bool {
        at[axis] = at[axis].wrapping_add_signed(if positive { 1 } else { -1 });
        if at[axis] >= self.size[axis] {
            return false;
        }
        // The inner body hides faces pointing into the solid core.
        let inside = (0..3).all(|i| at[i] > 0 && at[i] + 1 < self.size[i]);
        inside || self.cells[index(at, self.size)].painted != 0
    }

    fn point(&self, at: Position, corner: usize) -> Point {
        let mut point = self.corners[0];
        for axis in 0..3 {
            let t = (at[axis] + ((corner >> axis) & 1)) as f32 / self.size[axis] as f32;
            let end = self.corners[1 << axis];
            point = std::array::from_fn(|i| point[i] + (end[i] - self.corners[0][i]) * t);
        }
        point
    }
}
