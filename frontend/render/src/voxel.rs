// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Compact world-space block surfaces with a tiled atlas and camera-relative projection.
use super::{Gpu, Viewport, pipeline::Pipeline};
use bytemuck::{Pod, Zeroable};
use wgpu::*;

/// Face order is -X, +X, -Y, +Y, -Z, +Z. The mask controls layer visibility.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BlockFace {
    pub at: [i32; 3],
    pub side: u8,
    pub texture: u8,
    pub mask: u8,
    pub opacity: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Tile {
    face: BlockFace,
    extent: [u16; 2],
}

impl Tile {
    fn axes(&self) -> [usize; 3] {
        match self.face.side / 2 {
            0 => [2, 1, 0],
            1 => [0, 2, 1],
            _ => [0, 1, 2],
        }
    }

    fn key(&self, direction: usize) -> ([u8; 4], i32, u16, i32, i32) {
        let face = self.face;
        let [across, up, normal] = self.axes();
        let coordinates = [face.at[across], face.at[up]];
        (
            [face.opacity, face.mask, face.texture, face.side],
            face.at[normal],
            self.extent[1 - direction],
            coordinates[1 - direction],
            coordinates[direction],
        )
    }
}

// Merge runs, then merge neighboring runs of equal width. UVs repeat per block.
fn merge(tiles: &mut Vec<Tile>, direction: usize) {
    tiles.sort_unstable_by_key(|tile| tile.key(direction));
    tiles.dedup_by(|next, previous| {
        let (material, plane, span, row, start) = previous.key(direction);
        let end = start.checked_add(i32::from(previous.extent[direction]));
        if let Some(end) = end
            && next.key(direction) == (material, plane, span, row, end)
            && let Some(total) = previous.extent[direction].checked_add(next.extent[direction])
        {
            previous.extent[direction] = total;
            return true;
        }
        false
    });
}

pub struct Chunk {
    vertices: Option<Buffer>,
    opaque: u32,
    total: u32,
}

impl Chunk {
    pub fn upload(faces: impl Iterator<Item = BlockFace>) -> Option<Self> {
        let gpu = Gpu::active()?;
        let mut tiles: Vec<_> = faces
            .map(|face| Tile {
                face,
                extent: [1, 1],
            })
            .collect();
        if tiles.iter().any(|tile| tile.face.side >= 6) {
            return None;
        }
        merge(&mut tiles, 0);
        merge(&mut tiles, 1);
        // Opaque geometry is the suffix of the opacity-sorted instance buffer.
        let split = tiles.partition_point(|tile| tile.face.opacity < 255);
        let (vertices, total) = if tiles.is_empty() {
            (None, 0)
        } else {
            let (vertices, count) = gpu.vertices(&tiles)?;
            (Some(vertices), count)
        };
        Some(Self {
            vertices,
            opaque: u32::try_from(split).ok()?,
            total,
        })
    }

    fn draw(&self, pass: &mut RenderPass<'_>, translucent: bool) {
        let Some(buffer) = &self.vertices else {
            return;
        };
        let range = if translucent {
            0..self.opaque
        } else {
            self.opaque..self.total
        };
        if !range.is_empty() {
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..4, range);
        }
    }
}

pub struct Camera {
    pub eye: [f64; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub focal: f32,
    pub near: f32,
    pub fog: [f32; 2],
    pub background: [u8; 3],
    pub layers: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    origin: [i32; 4],
    offset: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    background: [f32; 4],
    fog: [f32; 4],
}

impl Camera {
    fn uniforms(&self, size: [u32; 2]) -> Uniforms {
        let [x, y, z] = self.eye.map(|v| v.floor() as i32);
        let [dx, dy, dz] = self.eye.map(|v| (v - v.floor()) as f32);
        let basis = |[x, y, z]: [f32; 3], scale| [x, y, z, scale];
        let [red, green, blue] = self.background.map(|v| f32::from(v) / 255.);
        Uniforms {
            origin: [x, y, z, self.layers.into()],
            offset: [dx, dy, dz, 0.],
            right: basis(self.right, 2. * self.focal / size[0] as f32),
            up: basis(self.up, 2. * self.focal / size[1] as f32),
            forward: basis(self.forward, self.near),
            background: [red, green, blue, 1.],
            fog: [self.fog[0], self.fog[1], 0., 0.],
        }
    }
}

pub struct World {
    solid: Pipeline,
    fluid: Pipeline,
}

impl World {
    /// A vertical strip of square RGBA tiles ordered by texture index.
    pub fn new(side: u32, atlas: &[u8]) -> Option<Self> {
        let gpu = Gpu::active()?;
        let pipeline = |transparent| {
            let layout = VertexBufferLayout {
                array_stride: size_of::<Tile>() as u64,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![0=>Sint32x3,1=>Uint8x4,2=>Uint16x2],
            };
            let shader = include_wgsl!("shaders/voxel.wgsl");
            gpu.bind_atlas::<Uniforms>(gpu.pipeline(shader, layout, 1, transparent), side, atlas)
        };
        Some(Self {
            solid: pipeline(false)?,
            fluid: pipeline(true)?,
        })
    }

    /// Submit visible chunks near to far. Fluids composite in reverse after opaque depth.
    pub fn draw(
        &mut self,
        viewport: &mut Viewport,
        size: [u32; 2],
        camera: &Camera,
        chunks: &[&Chunk],
    ) -> Option<Vec<u8>> {
        let gpu = Gpu::active()?;
        let data = camera.uniforms(size);
        let [r, g, b, a] = data.background.map(f64::from);
        gpu.render(viewport, size, 1, Color { r, g, b, a }, |pass| {
            gpu.bind(&self.solid, pass, &data);
            chunks.iter().for_each(|chunk| chunk.draw(pass, false));
            gpu.bind(&self.fluid, pass, &data);
            chunks.iter().rev().for_each(|chunk| chunk.draw(pass, true));
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/render/src/voxel.rs"]
mod tests;
