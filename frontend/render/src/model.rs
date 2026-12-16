// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A retained articulated mesh. Only joint matrices change between frames.
use super::{Gpu, Viewport, pipeline::Pipeline};
use bytemuck::{Pod, Zeroable};
use wgpu::*;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Quad {
    pub origin: [f32; 3],
    pub across: [f32; 3],
    pub down: [f32; 3],
    /// Atlas origin and signed extent in texels.
    pub uv: [f32; 4],
    pub joint: u32,
}

/// Column-major transforms from model space to view space.
pub type Pose = [[[f32; 4]; 4]; 32];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    pose: Pose,
    scale: [f32; 4],
}

pub struct Model {
    pipeline: Pipeline,
    faces: Buffer,
    count: u32,
}

impl Model {
    pub fn upload(quads: &[Quad], atlas_width: u32, rgba: &[u8]) -> Option<Self> {
        let gpu = Gpu::active()?;
        if quads.is_empty() || quads.iter().any(|face| face.joint >= 32) {
            return None;
        }
        let layout = VertexBufferLayout {
            array_stride: size_of::<Quad>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32x4,4=>Uint32],
        };
        static PIPELINE: std::sync::OnceLock<RenderPipeline> = std::sync::OnceLock::new();
        let pipeline = PIPELINE
            .get_or_init(|| gpu.pipeline(include_wgsl!("shaders/model.wgsl"), layout, 4, false))
            .clone();
        Some(Self {
            pipeline: Pipeline::new::<Uniforms>(gpu, pipeline, atlas_width, rgba)?,
            faces: gpu.buffer(quads, BufferUsages::VERTEX),
            count: quads.len() as u32,
        })
    }

    /// GPUI expects tightly packed BGRA with straight alpha.
    pub fn draw(
        &mut self,
        viewport: &mut Viewport,
        size: [u32; 2],
        height: f32,
        pose: &Pose,
    ) -> Option<Vec<u8>> {
        let gpu = Gpu::active()?;
        let scale = 2. / height;
        let data = Uniforms {
            pose: *pose,
            scale: [
                scale * size[1] as f32 / size[0] as f32,
                -scale,
                -0.5 / height,
                0.5,
            ],
        };
        let mut pixels = viewport.render(size, 4, Color::TRANSPARENT, |pass| {
            self.pipeline.bind(gpu, pass, &data);
            pass.set_vertex_buffer(0, self.faces.slice(..));
            pass.draw(0..4, 0..self.count);
        })?;
        straighten_alpha(&mut pixels);
        Some(pixels)
    }
}

fn straighten_alpha(pixels: &mut [u8]) {
    // The multisample resolve averages RGB with the transparent clear color.
    for [blue, green, red, alpha] in pixels.as_chunks_mut::<4>().0 {
        if *alpha == 0 || *alpha == 255 {
            continue;
        }
        for channel in [blue, green, red] {
            *channel = (u16::from(*channel) * 255 / u16::from(*alpha)).min(255) as u8;
        }
    }
}
