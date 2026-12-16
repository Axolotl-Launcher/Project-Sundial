// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Orthographic textured boxes. A projected face is a parallelogram, so one
//! inverse transform per face suffices for pixel sampling and depth testing.
use image::{Rgba, RgbaImage};

const WIDTH: u32 = 384;
const HEIGHT: u32 = 512;
type Point = [f32; 3];

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: -0.36,
            pitch: 0.13,
            zoom: 1.,
        }
    }
}

pub(super) struct Surface {
    pub pixels: RgbaImage,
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
    pub fn new(orbit: Orbit) -> Self {
        Self {
            pixels: RgbaImage::new(WIDTH, HEIGHT),
            depth: vec![f32::NEG_INFINITY; (WIDTH * HEIGHT) as usize],
            orbit,
        }
    }

    fn project(&self, block: &Block, position: Point) -> Point {
        let [mut x, mut y, mut z] = std::array::from_fn(|i| position[i] - block.pivot[i]);
        (y, z) = rotate(y, z, block.tilt);
        (x, y) = rotate(x, y, block.roll);
        (x, z) = rotate(x + block.pivot[0], z + block.pivot[2], -self.orbit.yaw);
        (y, z) = rotate(y + block.pivot[1] - 16., z, -self.orbit.pitch);
        let scale = self.orbit.zoom * HEIGHT as f32 / 38.;
        [
            WIDTH as f32 / 2. + x * scale,
            HEIGHT as f32 / 2. + y * scale,
            z * scale,
        ]
    }

    pub fn draw(
        &mut self,
        block: &Block,
        image: &RgbaImage,
        uv: [u32; 2],
        inflate: f32,
        mirror: bool,
    ) {
        let corners: [Point; 8] =
            std::array::from_fn(|corner| self.project(block, block.corner(corner, inflate)));
        self.draw_faces(corners, block.size, image, uv, mirror);
    }

    pub fn draw_cape(&mut self, block: &Block, image: &RgbaImage) {
        // The cape's first atlas face points away from the player's back.
        // Flip local X and Z together before the shoulder tilt to keep the artwork readable.
        let corners =
            std::array::from_fn(|corner| self.project(block, block.corner(corner ^ 0b101, 0.)));
        self.draw_faces(corners, block.size, image, [0, 0], false);
    }

    fn draw_faces(
        &mut self,
        corners: [Point; 8],
        size: Point,
        image: &RgbaImage,
        uv: [u32; 2],
        mirror: bool,
    ) {
        let [width, height, depth] = size.map(|n| n as u32);
        let [u, v] = uv;
        let left = [u, v + depth, depth, height];
        let right = [u + depth + width, v + depth, depth, height];
        let faces = [
            ([4, 5, 6], [u + depth, v + depth, width, height]),
            ([1, 0, 3], [u + 2 * depth + width, v + depth, width, height]),
            ([0, 4, 2], if mirror { right } else { left }),
            ([5, 1, 7], if mirror { left } else { right }),
            ([0, 1, 4], [u + depth, v, width, depth]),
            ([6, 7, 2], [u + depth + width, v, width, depth]),
        ];
        for (indices, rect) in faces {
            face(self, image, indices.map(|i| corners[i]), rect, mirror);
        }
    }
}

fn face(
    surface: &mut Surface,
    texture: &RgbaImage,
    [origin, right, bottom]: [Point; 3],
    rect: [u32; 4],
    mirror: bool,
) {
    let horizontal: Point = std::array::from_fn(|i| right[i] - origin[i]);
    let vertical: Point = std::array::from_fn(|i| bottom[i] - origin[i]);
    let det = horizontal[0] * vertical[1] - vertical[0] * horizontal[1];
    if det < 0.01 {
        return;
    }
    let shade = lighting(horizontal, vertical, det);
    let [u, v, width, height] = rect;
    let range = |axis: usize, end| {
        let min = origin[axis] + horizontal[axis].min(0.) + vertical[axis].min(0.);
        let max = origin[axis] + horizontal[axis].max(0.) + vertical[axis].max(0.);
        min.floor() as u32..(max.ceil() as u32).min(end)
    };
    let columns = range(0, WIDTH);
    for (x, y) in range(1, HEIGHT).flat_map(|y| columns.clone().map(move |x| (x, y))) {
        let dy = y as f32 + 0.5 - origin[1];
        let dx = x as f32 + 0.5 - origin[0];
        let across = (dx * vertical[1] - dy * vertical[0]) / det;
        let down = (dy * horizontal[0] - dx * horizontal[1]) / det;
        if !(0.0..1.0).contains(&across) || !(0.0..1.0).contains(&down) {
            continue;
        }
        let index = (y * WIDTH + x) as usize;
        let z = origin[2] + across * horizontal[2] + down * vertical[2];
        if z <= surface.depth[index] {
            continue;
        }
        let column = (across * width as f32) as u32;
        let tx = u + if mirror { width - 1 - column } else { column };
        let ty = v + (down * height as f32) as u32;
        let [red, green, blue, alpha] = texture.get_pixel(tx, ty).0;
        if alpha < 26 {
            continue;
        }
        let lit = |channel| (f32::from(channel) * shade) as u8;
        surface
            .pixels
            .put_pixel(x, y, Rgba([lit(red), lit(green), lit(blue), 255]));
        surface.depth[index] = z;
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
