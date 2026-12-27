// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Retained, atlas-textured block models for orbit and first-person views.
use super::{
    Gpu, Viewport, active_gpu,
    pipeline::{Culling, Pipeline},
};
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;
use wgpu::*;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Face {
    pub origin: [f32; 3],
    pub across: [f32; 3],
    pub down: [f32; 3],
    pub uv: [f32; 4],
    pub tint: [u8; 4],
    /// Vertical correction for the far corner of a sloping fluid quad.
    pub warp: f32,
    /// Project the star field across adjacent portal faces in screen space.
    pub portal: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct View {
    pub eye: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub forward: [f32; 4],
}

pub struct Structure {
    solid: Pipeline,
    blend: Pipeline,
    opaque: Vec<(Buffer, u32)>,
    _gpu: Arc<Gpu>,
}

impl Structure {
    pub fn new(width: u32, atlas: &[u8]) -> Option<Self> {
        let gpu = active_gpu()?;
        let bind = |blend| {
            let layout = VertexBufferLayout {
                array_stride: size_of::<Face>() as u64,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32x4,4=>Unorm8x4,5=>Float32,6=>Uint32],
            };
            let pipeline = gpu.pipeline(
                include_wgsl!("shaders/structure.wgsl"),
                layout,
                4,
                blend,
                Culling::Back,
            );
            gpu.bind_atlas::<View>(pipeline, width, atlas)
        };
        Some(Self {
            solid: bind(false)?,
            blend: bind(true)?,
            opaque: Vec::new(),
            _gpu: gpu,
        })
    }
    pub fn update(&mut self, faces: &[Face]) -> Option<()> {
        let gpu = active_gpu()?;
        self.opaque = faces
            .chunks(262144)
            .map(|batch| gpu.vertices(batch))
            .collect::<Option<_>>()?;
        Some(())
    }
    pub fn draw(
        &self,
        viewport: &mut Viewport,
        size: [u32; 2],
        view: &View,
        transparent: &[Face],
    ) -> Option<Vec<u8>> {
        let gpu = active_gpu()?;
        let blended = transparent
            .chunks(262144)
            .map(|batch| gpu.vertices(batch))
            .collect::<Option<Vec<_>>>()?;
        viewport.render(&gpu, size, 4, Color::TRANSPARENT, |pass| {
            gpu.bind(&self.solid, pass, view);
            draw_batches(pass, &self.opaque);
            gpu.bind(&self.blend, pass, view);
            draw_batches(pass, &blended);
        })
    }
}
fn draw_batches(pass: &mut RenderPass<'_>, batches: &[(Buffer, u32)]) {
    for (buffer, count) in batches {
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..4, 0..*count);
    }
}
