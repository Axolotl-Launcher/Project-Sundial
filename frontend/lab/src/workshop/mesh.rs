// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Block, Filters, Selection};
use super::{Doc, assets::Assets, camera::*};
use axlauncher_render::{
    Viewport,
    structure::{Face, Structure, View},
};
use std::sync::Arc;

pub(super) fn blocks(doc: &Doc) -> impl Iterator<Item = (Block, usize)> + '_ {
    (0..doc.regions().len()).flat_map(|r| {
        doc.chunks(r)
            .flat_map(move |(at, chunk)| chunk_blocks(r, at, chunk))
    })
}
#[derive(Default)]
pub(super) struct Scene {
    gpu: Option<Structure>,
    target: Viewport,
    solid: Vec<Face>,
    blend: Vec<Face>,
    hits: Arc<Vec<(Block, Face)>>,
}
struct Shape {
    faces: Vec<Face>,
    solid: bool,
}
impl Shape {
    fn new(faces: Vec<Face>) -> Self {
        let solid = faces.len() == 6
            && faces.iter().all(|f| {
                f.tint[3] == 255 && dot(f.across, f.across) > 0.999 && dot(f.down, f.down) > 0.999
            });
        Self { faces, solid }
    }
}
impl Scene {
    pub fn pick_faces(&self) -> Arc<Vec<(Block, Face)>> {
        self.hits.clone()
    }
    pub fn build(
        &mut self,
        doc: &Doc,
        filter: &Filters,
        selection: &Selection,
        measure: &[Block],
    ) -> Result<(), String> {
        let assets = Assets::get()?;
        let shapes = doc
            .palette()
            .iter()
            .map(|s| Shape::new(assets.geometry(s)))
            .collect::<Vec<_>>();
        self.hits = Arc::default();
        let mut hits = Vec::new();
        mesh_blocks(doc, filter, &shapes, selection, measure, &mut hits)?;
        self.solid.clear();
        self.blend.clear();
        for &(_, face) in &hits {
            self.push(face);
        }
        self.hits = Arc::new(hits);
        self.guides(doc, filter, measure);
        if self.gpu.is_none() && Viewport::initialize_on_worker() {
            self.gpu = assets.gpu();
        }
        if let Some(gpu) = &mut self.gpu
            && gpu.update(&self.solid).is_none()
        {
            self.gpu = None;
        }
        Ok(())
    }
    fn push(&mut self, face: Face) {
        if face.tint[3] == 255 {
            self.solid.push(face)
        } else {
            self.blend.push(face)
        }
    }
    pub fn draw(&mut self, size: [u32; 2], view: View) -> Result<Vec<u8>, String> {
        let depth = |f: &Face| {
            dot(
                add(f.origin, mul(add(f.across, f.down), 0.5)),
                xyz(view.forward),
            )
        };
        self.blend
            .sort_unstable_by(|a, b| depth(b).total_cmp(&depth(a)));
        if let Some(gpu) = &self.gpu
            && let Some(frame) = gpu.draw(&mut self.target, size, &view, &self.blend)
        {
            return Ok(frame);
        }
        Ok(Assets::get()?.raster(size, view, self.solid.iter().chain(&self.blend)))
    }
    fn guides(&mut self, doc: &Doc, filter: &Filters, measure: &[Block]) {
        let [x, _, z] = doc.size().map(|n| n as f32);
        let height = filter.offset(doc, doc.max())[1] + 1.;
        let extent = [x, height, z];
        if filter.grid {
            self.grid(extent);
        }
        if filter.bounds {
            self.bounds(extent);
        }
        if let [a, b] = measure {
            let start = filter.offset(doc, a.1);
            self.line(
                add(start, [0.5; 3]),
                sub(filter.offset(doc, b.1), start),
                0.045,
                [255, 195, 70, 255],
            );
        }
    }
    fn line(&mut self, origin: V, across: V, width: f32, tint: [u8; 4]) {
        for (axis, sign) in (0..3).flat_map(|axis| [-1., 1.].map(move |sign| (axis, sign))) {
            let mut down = [0.; 3];
            down[axis] = width * sign;
            self.push(Face {
                origin: sub(origin, mul(down, 0.5)),
                across,
                down,
                warp: 0.,
                portal: 0,
                uv: [-1.; 4],
                tint,
            });
        }
    }
}
fn place(mut face: Face, offset: V, highlight: bool) -> Face {
    face.origin = add(face.origin, offset);
    if face.portal != 0 {
        if highlight {
            face.tint = [100, 210, 255, 255];
        }
        return face;
    }
    let n = cross(face.down, face.across);
    let l = 0.74 + 0.24 * n[1] + 0.09 * n[2] - 0.04 * n[0];
    for (i, c) in face.tint[..3].iter_mut().enumerate() {
        let value = *c as f32 * l;
        *c = if highlight {
            value * 0.45 + [21., 116., 153.][i]
        } else {
            value
        } as u8;
    }
    face
}
fn occluded(doc: &Doc, (r, p): Block, f: Face, filter: &Filters, shapes: &[Shape]) -> bool {
    let n = cross(f.down, f.across);
    let Some(axis) = n.iter().position(|v| v.abs() > 0.999) else {
        return false;
    };
    if axis == 1 && filter.spacing > 0 {
        return false;
    }
    let sign = n[axis].signum();
    if (f.origin[axis] - sign.max(0.)).abs() > 0.001 {
        return false;
    }
    let mut next = p;
    let Some(coord) = p[axis].checked_add(sign as i32) else {
        return false;
    };
    next[axis] = coord;
    if !filter.visible((r, next)) {
        return false;
    }
    let index = doc.block(r, next) as usize;
    index != 0
        && (shapes[index].solid
            || index == doc.block(r, p) as usize
                && f.tint[3] < 255
                && (filter.seamless || !doc.palette()[index].name.ends_with("glass")))
}

pub(super) fn chunk_blocks(
    r: usize,
    at: [i32; 3],
    chunk: &[u32],
) -> impl Iterator<Item = (Block, usize)> + '_ {
    chunk
        .iter()
        .enumerate()
        .filter(|(_, v)| **v != 0)
        .map(move |(i, v)| {
            let local = [i % 16, i / 256, i / 16 % 16];
            (
                (r, std::array::from_fn(|j| at[j] * 16 + local[j] as i32)),
                *v as usize,
            )
        })
}
impl Scene {
    fn grid(&mut self, extent: V) {
        for axis in [0, 2] {
            self.grid_axis(extent, axis);
        }
    }
    fn grid_axis(&mut self, extent: V, axis: usize) {
        let end = extent[axis] as usize;
        let step = (end / 128).max(1);
        for i in (0..=end).step_by(step) {
            let mut p = [0., -0.018, 0.];
            p[axis] = i as f32;
            let mut d = [0.; 3];
            d[2 - axis] = extent[2 - axis];
            self.line(p, d, 0.018, [132, 152, 183, 128]);
        }
    }
    fn bounds(&mut self, extent: V) {
        for (axis, mask) in (0..3).flat_map(|axis| (0..4).map(move |mask| (axis, mask))) {
            let mut start = [0.; 3];
            start[(axis + 1) % 3] = extent[(axis + 1) % 3] * (mask & 1) as f32;
            start[(axis + 2) % 3] = extent[(axis + 2) % 3] * (mask >> 1) as f32;
            let mut delta = [0.; 3];
            delta[axis] = extent[axis];
            self.line(start, delta, 0.025, [107, 182, 252, 200]);
        }
    }
}

fn mesh_blocks(
    doc: &Doc,
    filter: &Filters,
    shapes: &[Shape],
    selection: &Selection,
    measure: &[Block],
    hits: &mut Vec<(Block, Face)>,
) -> Result<(), String> {
    for (block, index) in blocks(doc).filter(|(b, _)| filter.visible(*b)) {
        let offset = filter.offset(doc, block.1);
        let highlighted = selection.contains(&block) || measure.contains(&block);
        let model = &shapes[index].faces;
        let fluid = super::fluid::geometry(doc, block, filter, &doc.palette()[index], model);
        let visible = fluid
            .as_deref()
            .unwrap_or(model)
            .iter()
            .copied()
            .filter(|face| {
                (filter.translucent || face.tint[3] == 255)
                    && !occluded(doc, block, *face, filter, shapes)
            });
        hits.extend(visible.map(|face| (block, place(face, offset, highlighted))));
        if hits.len() >= 4_000_000 {
            return Err("Too many visible faces".into());
        }
    }
    Ok(())
}
