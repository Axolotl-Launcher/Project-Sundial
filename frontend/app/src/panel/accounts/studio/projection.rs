// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Orthographic textured boxes. A projected face is a parallelogram, so one
//! inverse transform per face suffices for pixel sampling and depth testing.
mod finish;
pub(super) use finish::shadow;
mod layer;
pub(super) use layer::draw_overlay;

use image::{Rgba, RgbaImage};

const ALPHA_CUTOFF: u8 = 26;

pub(super) type Point = [f32; 3];

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: -0.36,
            pitch: 0.13,
        }
    }
}

pub(super) struct Surface {
    pixels: RgbaImage,
    edges: Option<Edges>,
    depth: Vec<f32>,
    orbit: Orbit,
}

pub(super) struct Block {
    pub center: Point,
    pub size: Point,
    pub pivot: Point,
    pub tilt: f32,
    pub roll: f32,
}

impl Surface {
    pub fn new(orbit: Orbit, height: u32) -> Self {
        let width = height * 3 / 4;
        Self {
            pixels: RgbaImage::new(width, height),
            edges: None,
            depth: vec![f32::NEG_INFINITY; (width * height) as usize],
            orbit,
        }
    }

    pub fn supersampled(orbit: Orbit) -> Self {
        let mut surface = Self::new(orbit, 512);
        surface.edges = Some(Edges {
            lookup: vec![0; surface.depth.len()],
            pixels: Vec::new(),
        });
        surface
    }
}

pub(super) fn transform(block: &Block, position: Point, orbit: Orbit) -> Point {
    let [mut x, mut y, mut z] = std::array::from_fn(|i| position[i] - block.pivot[i]);
    (y, z) = rotate(y, z, block.tilt);
    (x, y) = rotate(x, y, block.roll);
    (x, z) = rotate(x + block.pivot[0], z + block.pivot[2], -orbit.yaw);
    (y, z) = rotate(y + block.pivot[1] - 16., z, -orbit.pitch);
    [x, y, z]
}

impl Painter for Surface {
    fn project(&self, block: &Block, position: Point) -> Point {
        let [x, y, z] = transform(block, position, self.orbit);
        let (width, height) = self.pixels.dimensions();
        let scale = height as f32 / 38.;
        [
            width as f32 / 2. + x * scale,
            height as f32 / 2. + y * scale,
            z * scale,
        ]
    }

    fn face(
        &mut self,
        texture: &RgbaImage,
        points: [Point; 3],
        rect: [u32; 4],
        mirror: bool,
        flip_v: bool,
    ) {
        face(self, texture, points, rect, mirror, flip_v);
    }
}

pub(super) trait Painter: Sized {
    fn begin(&mut self, _block: &Block) -> bool {
        true
    }
    fn project(&self, block: &Block, position: Point) -> Point;
    fn face(
        &mut self,
        texture: &RgbaImage,
        points: [Point; 3],
        rect: [u32; 4],
        mirror: bool,
        flip_v: bool,
    );

    fn draw(&mut self, block: &Block, image: &RgbaImage, uv: [u32; 2], inflate: f32, mirror: bool) {
        if !self.begin(block) {
            return;
        }
        let corners: [Point; 8] =
            std::array::from_fn(|corner| self.project(block, block.corner(corner, inflate)));
        self.draw_faces(corners, block.size, image, uv, mirror);
    }

    fn draw_cape(&mut self, block: &Block, image: &RgbaImage) {
        // The cape's first atlas face points away from the player's back.
        // Flip local X and Z together before the shoulder tilt to keep the artwork readable.
        if !self.begin(block) {
            return;
        }
        let corners =
            std::array::from_fn(|corner| self.project(block, block.corner(corner ^ 0b101, 0.)));
        self.draw_faces(corners, block.size, image, [0, 0], false);
    }

    fn draw_wing(&mut self, block: &Block, image: &RgbaImage, mirror: bool) {
        if !self.begin(block) {
            return;
        }
        let corners = std::array::from_fn(|index| self.project(block, block.corner(index, 1.)));
        self.draw_faces(corners, block.size, image, [22, 0], mirror);
    }

    fn draw_faces(
        &mut self,
        corners: [Point; 8],
        size: Point,
        image: &RgbaImage,
        uv: [u32; 2],
        mirror: bool,
    ) {
        for (indices, rect, flip_v) in faces(size, uv, mirror) {
            self.face(image, indices.map(|i| corners[i]), rect, mirror, flip_v);
        }
    }
}

fn faces(size: Point, uv: [u32; 2], mirror: bool) -> [([usize; 3], [u32; 4], bool); 6] {
    let [width, height, depth] = size.map(|n| n as u32);
    let [u, v] = uv;
    let left = [u, v + depth, depth, height];
    let right = [u + depth + width, v + depth, depth, height];
    [
        ([4, 5, 6], [u + depth, v + depth, width, height], false),
        (
            [1, 0, 3],
            [u + 2 * depth + width, v + depth, width, height],
            false,
        ),
        ([0, 4, 2], if mirror { right } else { left }, false),
        ([5, 1, 7], if mirror { left } else { right }, false),
        ([0, 1, 4], [u + depth, v, width, depth], false),
        // Keep the outward +Y winding for lighting; Minecraft reverses only
        // the UV strip's V axis on this face.
        ([6, 7, 2], [u + depth + width, v, width, depth], true),
    ]
}

fn face(
    surface: &mut Surface,
    texture: &RgbaImage,
    [origin, right, bottom]: [Point; 3],
    rect: [u32; 4],
    mirror: bool,
    flip_v: bool,
) {
    let horizontal: Point = std::array::from_fn(|i| right[i] - origin[i]);
    let vertical: Point = std::array::from_fn(|i| bottom[i] - origin[i]);
    // Entity layers render without back-face culling; depth still resolves the
    // visible side, and transparent texels let the inner side show through.
    let det = horizontal[0] * vertical[1] - vertical[0] * horizontal[1];
    if det.abs() < 0.01 {
        return;
    }
    let shade = lighting(horizontal, vertical, det);
    let [_, _, width, height] = rect;
    let range = |axis: usize, end| {
        let min = origin[axis] + horizontal[axis].min(0.) + vertical[axis].min(0.);
        let max = origin[axis] + horizontal[axis].max(0.) + vertical[axis].max(0.);
        min.floor() as u32..(max.ceil() as u32).min(end)
    };
    let stride = surface.pixels.width();
    let columns = range(0, stride);
    let samples = Footprint::new(horizontal, vertical, det.recip());
    let plane = TexturedFace {
        texture,
        rect,
        mirror,
        flip_v,
        shade,
        origin,
        horizontal,
        vertical,
        inverse: det.recip(),
    };
    for (x, y) in
        range(1, surface.pixels.height()).flat_map(|y| columns.clone().map(move |x| (x, y)))
    {
        let dy = y as f32 + 0.5 - origin[1];
        let dx = x as f32 + 0.5 - origin[0];
        let position = plane.position(dx, dy);
        let index = (y * stride + x) as usize;
        if samples.outside(position) {
            continue;
        }
        if let Some(edges) = &mut surface.edges
            && (edges.lookup[index] != 0 || samples.crosses_texel(position, width, height))
        {
            let initial = Sample {
                depth: surface.depth[index],
                color: *surface.pixels.get_pixel(x, y),
            };
            edges.paint(index, initial, &plane, position, &samples);
            continue;
        }
        if position[2] <= surface.depth[index] {
            continue;
        }
        if let Some(color) = plane.color(position) {
            surface.pixels.put_pixel(x, y, color);
            surface.depth[index] = position[2];
        }
    }
}

struct TexturedFace<'a> {
    texture: &'a RgbaImage,
    rect: [u32; 4],
    mirror: bool,
    flip_v: bool,
    shade: f32,
    origin: Point,
    horizontal: Point,
    vertical: Point,
    inverse: f32,
}

impl TexturedFace<'_> {
    fn position(&self, dx: f32, dy: f32) -> Point {
        let across = (dx * self.vertical[1] - dy * self.vertical[0]) * self.inverse;
        let down = (dy * self.horizontal[0] - dx * self.horizontal[1]) * self.inverse;
        let depth = self.origin[2] + across * self.horizontal[2] + down * self.vertical[2];
        [across, down, depth]
    }

    fn color(&self, [across, down, _]: Point) -> Option<Rgba<u8>> {
        if !(0.0..1.0).contains(&across) || !(0.0..1.0).contains(&down) {
            return None;
        }
        let [u, v, width, height] = self.rect;
        let column = (across * width as f32) as u32;
        let tx = u + if self.mirror {
            width - 1 - column
        } else {
            column
        };
        let row = (down * height as f32) as u32;
        let ty = v + if self.flip_v { height - 1 - row } else { row };
        let [red, green, blue, alpha] = self.texture.get_pixel(tx, ty).0;
        if alpha < ALPHA_CUTOFF {
            return None;
        }
        let lit = |channel| (f32::from(channel) * self.shade) as u8;
        Some(Rgba([lit(red), lit(green), lit(blue), 255]))
    }
}

// Rotate the grid to cover four distinct positions along each screen axis.
// Project these offsets into UV and depth once per face.
struct Footprint {
    offsets: [Point; 4],
    du: f32,
    dv: f32,
}

impl Footprint {
    fn new(horizontal: Point, vertical: Point, inverse: f32) -> Self {
        let offsets = [
            (-0.375, 0.125),
            (0.125, 0.375),
            (-0.125, -0.375),
            (0.375, -0.125),
        ]
        .map(|(x, y)| {
            let u = (x * vertical[1] - y * vertical[0]) * inverse;
            let v = (y * horizontal[0] - x * horizontal[1]) * inverse;
            [u, v, u * horizontal[2] + v * vertical[2]]
        });
        let du = offsets[0][0].abs().max(offsets[1][0].abs());
        let dv = offsets[0][1].abs().max(offsets[1][1].abs());
        Self { offsets, du, dv }
    }

    fn outside(&self, [u, v, _]: Point) -> bool {
        u < -self.du || u >= 1. + self.du || v < -self.dv || v >= 1. + self.dv
    }

    fn crosses_texel(&self, [u, v, _]: Point, width: u32, height: u32) -> bool {
        let crosses = |coordinate: f32, radius: f32, count: u32| {
            let value = coordinate * count as f32;
            let fraction = value - value.floor();
            fraction.min(1. - fraction) <= radius * count as f32
        };
        crosses(u, self.du, width) || crosses(v, self.dv, height)
    }
}

#[derive(Clone, Copy)]
struct Sample {
    depth: f32,
    color: Rgba<u8>,
}

// Only pixels straddling texels need independent depth and color samples.
struct Edges {
    lookup: Vec<u32>,
    pixels: Vec<(usize, [Sample; 4])>,
}

impl Edges {
    fn paint(
        &mut self,
        index: usize,
        initial: Sample,
        plane: &TexturedFace<'_>,
        position: Point,
        footprint: &Footprint,
    ) {
        let slot = &mut self.lookup[index];
        if *slot == 0 {
            self.pixels.push((index, [initial; 4]));
            *slot = self.pixels.len() as u32;
        }
        let samples = &mut self.pixels[*slot as usize - 1].1;
        for (sample, offset) in samples.iter_mut().zip(footprint.offsets) {
            let point = [
                position[0] + offset[0],
                position[1] + offset[1],
                position[2] + offset[2],
            ];
            sample.paint(plane, point);
        }
    }
}

impl Sample {
    fn paint(&mut self, plane: &TexturedFace<'_>, position: Point) {
        if position[2] > self.depth
            && let Some(color) = plane.color(position)
        {
            self.depth = position[2];
            self.color = color;
        }
    }
}

impl Block {
    fn corner(&self, index: usize, inflate: f32) -> Point {
        std::array::from_fn(|axis| {
            let sign = [-1., 1.][(index >> axis) & 1];
            self.center[axis] + sign * (self.size[axis] * 0.5 + inflate)
        })
    }
}

fn rotate(first: f32, second: f32, angle: f32) -> (f32, f32) {
    let (sin, cos) = angle.sin_cos();
    (first * cos - second * sin, first * sin + second * cos)
}

fn lighting(horizontal: Point, vertical: Point, nz: f32) -> f32 {
    let nx = horizontal[1] * vertical[2] - horizontal[2] * vertical[1];
    let ny = horizontal[2] * vertical[0] - horizontal[0] * vertical[2];
    let length = nx.hypot(ny).hypot(nz);
    0.69 + 0.37 * ((-0.34 * nx - 0.55 * ny + 0.78 * nz) / length).max(0.)
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/accounts/studio/projection.rs"]
mod tests;
