// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Orthographic projection with a depth buffer shared by the plan and orbit views.

mod cutaway;
mod pins;
mod shapes;
mod voxels;

use axlauncher_core::desktop::seed_map::{Feature, Layout, Part};
use axlauncher_ui::RenderImage;
use image::{Frame, Rgba, RgbaImage};
use pins::pins;
pub(super) use pins::{
    PIN_BORDER, PinHit, Pins, Target, landmarks, locate_container, pin_at, visible,
};
use std::sync::Arc;

/// The preview renders at this size, in the original's 4:3 frame.
pub(super) const WIDTH: u32 = 640;
pub(super) const HEIGHT: u32 = 480;
/// The frame size per screen axis, then a depth extent for the third.
const EXTENT: [u32; 3] = [WIDTH, HEIGHT, HEIGHT];
type Vec3 = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Frames,
    Blocks,
    Cutaway,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Orbit {
    /// Only the initial view determines the fit, so rotating never changes scale.
    pub home: [f32; 2],
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub plan: bool,
    pub cut: Option<i32>,
    pub focus: Option<usize>,
    /// World-space offset of the orbit pivot from the structure centre.
    pub pan: [f64; 3],
    pub mode: Mode,
    pub pins: Pins,
    pub tracked: Option<u32>,
}

impl Orbit {
    pub fn for_structure(kind: Feature) -> Self {
        if matches!(
            kind,
            Feature::Monument | Feature::Mansion | Feature::TrailRuins
        ) {
            Self {
                pins: Pins::Off,
                ..Self::facing(0.60, 0.57)
            }
        } else if kind == Feature::TrialChambers {
            Self {
                mode: Mode::Cutaway,
                pins: Pins::Off,
                ..Self::facing(0.52, 0.84)
            }
        } else {
            Self::default()
        }
    }

    fn facing(yaw: f32, pitch: f32) -> Self {
        Self {
            home: [yaw, pitch],
            yaw,
            pitch,
            zoom: 1.,
            plan: false,
            cut: None,
            focus: None,
            pan: [0.; 3],
            mode: Mode::Blocks,
            pins: Pins::Containers,
            tracked: None,
        }
    }
}

impl Default for Orbit {
    fn default() -> Self {
        Self::facing(0.62, 0.53)
    }
}

struct Projection {
    axes: [Vec3; 3],
    center: [f64; 3],
    scale: f32,
}

fn projected_interval(part: &Part, origin: [i32; 3], axes: &[Vec3; 3], i: usize) -> (f64, f64) {
    let mut near = 0.;
    let mut far = 0.;
    for (axis, row) in axes.iter().enumerate() {
        let left = f64::from(row[i]) * f64::from(part.min[axis] - origin[axis]);
        let right = f64::from(row[i]) * f64::from(part.max[axis] + 1 - origin[axis]);
        near += left.min(right);
        far += left.max(right);
    }
    (near, far)
}

fn projected_bounds(parts: &[Part], origin: [i32; 3], axes: &[Vec3; 3]) -> ([f64; 3], [f64; 3]) {
    if parts.iter().all(Part::is_guide) {
        return ([0.; 3], [1.; 3]);
    }
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for part in parts.iter().filter(|part| !part.is_guide()) {
        for i in 0..3 {
            let (near, far) = projected_interval(part, origin, axes, i);
            min[i] = min[i].min(near);
            max[i] = max[i].max(far);
        }
    }
    (min, max)
}

pub(super) fn axes([yaw, pitch]: [f32; 2]) -> [Vec3; 3] {
    let (s, c) = yaw.sin_cos();
    let (p, q) = pitch.sin_cos();
    [[c, s * p, s * q], [0., -q, p], [-s, c * p, c * q]]
}

impl Projection {
    fn looking_down(&self) -> bool {
        self.axes[1][2] > 0.
    }

    fn new(layout: &Layout, orbit: Orbit) -> Self {
        let (frame, view) = if orbit.plan {
            let plan = [[1., 0., 0.], [0., 0., 1.], [0., 1., 0.]];
            (plan, plan)
        } else {
            (axes(orbit.home), axes([orbit.yaw, orbit.pitch]))
        };
        let parts = orbit
            .focus
            .and_then(|index| layout.parts.get(index))
            .map_or(layout.parts.as_slice(), std::slice::from_ref);
        // Fitting against the live view would shift the pivot and zoom on
        // every turn of an asymmetric structure.
        let origin = parts.first().map_or([0; 3], |part| part.min);
        let (min, max) = projected_bounds(parts, origin, &frame);
        let fit = |i: usize| EXTENT[i] as f32 / (max[i] - min[i]).max(1.) as f32;
        let center = std::array::from_fn(|axis| {
            let midpoint = (0..3).map(|i| f64::from(frame[axis][i]) * (min[i] + max[i]) / 2.);
            f64::from(origin[axis]) + midpoint.sum::<f64>() + orbit.pan[axis]
        });
        Self {
            axes: view,
            center,
            scale: 0.91 * orbit.zoom * fit(0).min(fit(1)),
        }
    }

    fn pan_delta(&self, delta: [f32; 2]) -> [f64; 3] {
        let scale = self.scale.max(f32::EPSILON);
        self.axes
            .map(|row| f64::from((row[0] * delta[0] + row[1] * delta[1]) / scale))
    }

    /// Moving along the viewing ray leaves the orthographic image unchanged.
    /// Keep the previous depth if the centre looks through a gap.
    fn rotation_pan(&self, pan: [f64; 3], depth: f32) -> [f64; 3] {
        if !depth.is_finite() {
            return pan;
        }
        let distance = (depth - EXTENT[2] as f32 / 2.) / self.scale;
        std::array::from_fn(|i| pan[i] + f64::from(self.axes[i][2]) * f64::from(distance))
    }

    fn edges(&self, min: [i32; 3], max: [i32; 3]) -> [Vec3; 3] {
        std::array::from_fn(|axis| {
            self.axes[axis].map(|value| value * self.scale * (max[axis] + 1 - min[axis]) as f32)
        })
    }

    fn project_offset(&self, at: [i32; 3], shift: f64) -> Vec3 {
        let offset: Vec3 =
            std::array::from_fn(|i| (f64::from(at[i]) + shift - self.center[i]) as f32);
        std::array::from_fn(|i| {
            EXTENT[i] as f32 / 2.
                + self.scale
                    * (self.axes[0][i] * offset[0]
                        + self.axes[1][i] * offset[1]
                        + self.axes[2][i] * offset[2])
        })
    }
}

/// Moves the pivot so the structure follows a drag of delta preview pixels.
pub(super) fn panned(layout: &Layout, orbit: Orbit, delta: [f32; 2]) -> [f64; 3] {
    let projection = Projection::new(layout, orbit);
    let shift = projection.pan_delta(delta);
    std::array::from_fn(|axis| orbit.pan[axis] - shift[axis])
}

pub(super) struct Preview {
    pub orbit: Orbit,
    pub image: Arc<RenderImage>,
    pub rotation_pan: [f64; 3],
    pub hits: Vec<PinHit>,
}

struct Surface {
    projection: Projection,
    pixels: RgbaImage,
    depth: Vec<f32>,
    reversed: bool,
}

impl Surface {
    /// Draw the nearer layers first. Reversing the entire stream, including
    /// small boxes and faces, keeps equal-depth fragments in their original
    /// priority order when paired with the strict depth test in Scan.
    fn draw_order<T>(&self, items: &mut [T]) {
        if self.reversed {
            items.reverse();
        }
    }

    fn cuboid(&mut self, min: [i32; 3], max: [i32; 3], color: [u8; 3], outline: bool) {
        let origin = self.projection.project_offset(min, 0.);
        let edges = self.projection.edges(min, max);
        self.paint_box(origin, edges, color, outline);
    }

    fn paint_box(&mut self, origin: Vec3, edges: [Vec3; 3], color: [u8; 3], outline: bool) {
        let mut faces = [(0, 1, 2, 0.76), (1, 2, 0, 1.), (2, 0, 1, 0.59)];
        self.draw_order(&mut faces);
        for (normal, u, v, shade) in faces
            .into_iter()
            .filter(|&(n, _, _, _)| edges[n][2].abs() >= 0.0001)
        {
            let dir = edges[normal];
            let start = face_origin(origin, dir);
            let ink = color.map(|c| (f32::from(c) * shade) as u8);
            face(self, start, edges[u], edges[v], ink, outline, None);
        }
    }
}
fn face_origin(origin: Vec3, dir: Vec3) -> Vec3 {
    if dir[2] > 0. {
        std::array::from_fn(|i| origin[i] + dir[i])
    } else {
        origin
    }
}
struct Scan {
    origin: Vec3,
    across: Vec3,
    down: Vec3,
    det: f32,
    edge: f32,
    corners: Option<[f32; 4]>,
    ink: Rgba<u8>,
}
impl Scan {
    fn paint(&self, surface: &mut Surface, x: u32, y: u32, dy: f32) {
        let dx = x as f32 + 0.5 - self.origin[0];
        let along = (dx * self.down[1] - dy * self.down[0]) / self.det;
        let vertical = (dy * self.across[0] - dx * self.across[1]) / self.det;
        let outside = |t: f32| t < -0.0003 || 1. - t < -0.0003;
        if outside(along) || outside(vertical) {
            return;
        }
        let z = self.origin[2] + self.across[2] * along + self.down[2] * vertical;
        let depth = &mut surface.depth[(y * WIDTH + x) as usize];
        if z < *depth || (surface.reversed && z == *depth) {
            return;
        }
        *depth = z;
        let distance = along.min(1. - along).min(vertical.min(1. - vertical));
        let pixel = if self.edge > 0. && distance < self.edge {
            Rgba([38, 30, 25, 255])
        } else if let Some([nw, ne, sw, se]) = self.corners {
            let top = nw + (ne - nw) * along;
            let bottom = sw + (se - sw) * along;
            let seam = 0.86 + (distance * 3.5).clamp(0., 0.14);
            let light = (top + (bottom - top) * vertical) * seam;
            let [blue, green, red, _] = self.ink.0;
            let lit = |component| (f32::from(component) * light + 0.5) as u8;
            Rgba([lit(blue), lit(green), lit(red), 255])
        } else {
            self.ink
        };
        surface.pixels.put_pixel(x, y, pixel);
    }
}
fn face(
    surface: &mut Surface,
    origin: Vec3,
    across: Vec3,
    down: Vec3,
    color: [u8; 3],
    outline: bool,
    corners: Option<[f32; 4]>,
) {
    let det = across[0] * down[1] - down[0] * across[1];
    if det.abs() < 0.001 {
        return;
    }
    let range = |i: usize| {
        let a = origin[i] + across[i].min(0.) + down[i].min(0.);
        let b = origin[i] + across[i].max(0.) + down[i].max(0.);
        (a.floor() as u32)..(b.ceil() as u32).min(EXTENT[i])
    };
    let [red, green, blue] = color;
    let edge = if outline { 0.04 } else { 0. };
    let span = range(0);
    if span.is_empty() {
        return;
    }
    let row = Scan {
        origin,
        across,
        down,
        det,
        edge,
        corners,
        ink: Rgba([blue, green, red, 255]),
    };
    for y in range(1) {
        let dy = y as f32 + 0.5 - origin[1];
        for x in span.clone() {
            row.paint(surface, x, y, dy);
        }
    }
}
pub(super) fn render(layout: &Layout, orbit: Orbit) -> Preview {
    let mut surface = Surface {
        projection: Projection::new(layout, orbit),
        pixels: RgbaImage::new(WIDTH, HEIGHT),
        depth: vec![f32::NEG_INFINITY; (WIDTH * HEIGHT) as usize],
        reversed: false,
    };
    let cut = orbit.cut.unwrap_or(i32::MAX);
    let empty_focus = orbit
        .focus
        .is_some_and(|id| !layout.blocks.iter().any(|block| block.part == id));
    let frames = layout.blocks.is_empty() || orbit.mode == Mode::Frames || empty_focus;
    for (i, part) in layout.parts.iter().enumerate().filter(|_| frames) {
        if part.is_guide() || part.min[1] > cut || orbit.focus.is_some_and(|f| f != i) {
            continue;
        }
        let mut top = part.max;
        top[1] = top[1].min(cut);
        let color = if part.portal {
            [255, 162, 47]
        } else {
            [86, 156 + (i % 5) as u8 * 12, 210]
        };
        surface.cuboid(part.min, top, color, true);
    }
    let ceilings = (orbit.mode == Mode::Cutaway && orbit.focus.is_none())
        .then(|| cutaway::ceilings(&layout.parts));
    if !frames {
        let mut blocks = layout
            .blocks
            .iter()
            .filter(|block| {
                block.at[1] <= cut
                    && orbit.focus.is_none_or(|f| f == block.part)
                    && ceilings
                        .as_ref()
                        .is_none_or(|tops| block.at[1] <= tops[block.part])
            })
            .collect::<Vec<_>>();
        // Layout cells arrive in ascending world Y. Looking down, visit the roof first.
        surface.reversed = surface.projection.looking_down();
        voxels::paint(&mut surface, &mut blocks);
    }
    let hits = pins(layout, orbit)
        .into_iter()
        .map(|pin| pins::paint(&mut surface.pixels, &surface.projection, pin))
        .collect();
    let center_depth = surface.depth[((HEIGHT / 2) * WIDTH + WIDTH / 2) as usize];
    Preview {
        orbit,
        hits,
        rotation_pan: surface.projection.rotation_pan(orbit.pan, center_depth),
        image: Arc::new(RenderImage::new(vec![Frame::new(surface.pixels)])),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/details/projection.rs"]
mod tests;
