// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Doc;
use axlauncher_render::structure::View;

pub(super) type V = [f32; 3];
pub(super) fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
pub(super) fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
pub(super) fn mul(a: V, s: f32) -> V {
    a.map(|x| x * s)
}
pub(super) fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn xyz(v: [f32; 4]) -> V {
    [v[0], v[1], v[2]]
}
pub(super) fn cross(a: V, b: V) -> V {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}

#[derive(Clone, Copy, Default)]
pub(super) struct Camera {
    pub center: V,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub ortho: bool,
    pub walk: bool,
    pub speed: f32,
}
impl Camera {
    pub fn fit(doc: &Doc, spacing: f32) -> Self {
        let mut extent = doc.size().map(|d| d as f32);
        extent[1] += (extent[1] - 1.) * spacing;
        Self {
            center: mul(extent, 0.5),
            yaw: -0.72,
            pitch: -0.49,
            distance: dot(extent, extent).sqrt() * 1.38,
            speed: 8.,
            ..Self::default()
        }
    }
    pub fn view(self, size: [u32; 2]) -> View {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let f = [sy * cp, sp, -cy * cp];
        let right = [cy, 0., sy];
        let up = cross(right, f);
        let eye = sub(self.center, mul(f, self.distance));
        let scale = if self.walk { 1. } else { 2.1445 };
        let aspect = size[1] as f32 / size[0].max(1) as f32;
        let basis = |[x, y, z]: V, k| [x, y, z, k];
        View {
            eye: basis(
                eye,
                if self.ortho && !self.walk {
                    self.distance
                } else {
                    0.
                },
            ),
            right: basis(right, scale * aspect),
            up: basis(up, scale),
            forward: basis(f, 0.25),
        }
    }
    pub fn rotate(&mut self, dx: f32, dy: f32) {
        let eye = xyz(self.view([1, 1]).eye);
        let factor = if self.walk { 0.003 } else { -0.007 };
        self.yaw += dx * factor;
        self.pitch = (self.pitch - dy * factor).clamp(-1.565, 1.565);
        if self.walk {
            self.center = add(eye, mul(xyz(self.view([1, 1]).forward), self.distance))
        }
    }
    pub fn translate(&mut self, x: f32, y: f32, z: f32) {
        let view = self.view([1, 1]);
        let up = if self.walk {
            [0., 1., 0.]
        } else {
            xyz(view.up)
        };
        self.center = add(
            self.center,
            add(
                mul(xyz(view.right), x),
                add(mul(up, y), mul(xyz(view.forward), z)),
            ),
        );
    }
}

pub(super) fn project(view: View, p: V) -> Option<[f32; 2]> {
    let delta = sub(p, xyz(view.eye));
    let depth = dot(delta, xyz(view.forward));
    if depth < 0.02 {
        return None;
    }
    let scale = if view.eye[3] > 0. { view.eye[3] } else { depth };
    Some([
        dot(delta, xyz(view.right)) * view.right[3] / scale,
        dot(delta, xyz(view.up)) * view.up[3] / scale,
    ])
}

pub(super) fn ray(view: View, [x, y]: [f32; 2]) -> (V, V) {
    let shift = add(
        mul(xyz(view.right), x / view.right[3]),
        mul(xyz(view.up), y / view.up[3]),
    );
    let forward = xyz(view.forward);
    let eye = xyz(view.eye);
    if view.eye[3] > 0. {
        (add(eye, mul(shift, view.eye[3])), forward)
    } else {
        (eye, add(forward, shift))
    }
}

use axlauncher_render::structure::Face;
pub(super) fn hit(f: Face, eye: V, dir: V) -> Option<(f32, f32, f32)> {
    let first = triangle(f.origin, f.across, f.down, eye, dir);
    if first.is_some() {
        return first;
    }
    let warp = [0., f.warp, 0.];
    let end = add(add(f.origin, add(f.across, f.down)), warp);
    triangle(
        end,
        mul(add(f.across, warp), -1.),
        mul(add(f.down, warp), -1.),
        eye,
        dir,
    )
    .map(|(distance, u, v)| (distance, 1. - u, 1. - v))
}
fn triangle(origin: V, across: V, down: V, eye: V, dir: V) -> Option<(f32, f32, f32)> {
    let normal = cross(across, down);
    let denom = dot(dir, normal);
    if denom <= 0.000001 {
        return None;
    }
    let distance = dot(sub(origin, eye), normal) / denom;
    if distance < 0.02 {
        return None;
    }
    let delta = sub(add(eye, mul(dir, distance)), origin);
    let len = dot(normal, normal);
    let u = dot(cross(delta, down), normal) / len;
    let v = dot(cross(across, delta), normal) / len;
    (u >= 0. && v >= 0. && u + v <= 1.).then_some((distance, u, v))
}
