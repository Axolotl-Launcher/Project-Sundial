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

pub const MAX_JOINTS: usize = 32;
pub(super) const MODEL_SAMPLES: u32 = 4;

/// Column-major transforms from model space to view space.
pub type Pose = [[[f32; 4]; 4]; MAX_JOINTS];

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
    /// Upload on a worker. Atlas alpha uses cutout coverage: values below 26 are discarded,
    /// and surviving texels are opaque before multisample resolve.
    pub fn upload(quads: &[Quad], atlas_width: u32, rgba: &[u8]) -> Option<Self> {
        let gpu = Gpu::active()?;
        if let Some(face) = quads.iter().find(|face| face.joint as usize >= MAX_JOINTS) {
            tracing::warn!(joint = face.joint, MAX_JOINTS, "Invalid model joint");
            return None;
        }
        let (faces, count) = gpu.vertices(quads)?;
        let layout = VertexBufferLayout {
            array_stride: size_of::<Quad>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32x4,4=>Uint32],
        };
        static PIPELINE: std::sync::OnceLock<RenderPipeline> = std::sync::OnceLock::new();
        let pipeline = PIPELINE
            .get_or_init(|| {
                gpu.pipeline(
                    include_wgsl!("shaders/model.wgsl"),
                    layout,
                    MODEL_SAMPLES,
                    false,
                )
            })
            .clone();
        Some(Self {
            pipeline: gpu.bind_atlas::<Uniforms>(pipeline, atlas_width, rgba)?,
            faces,
            count,
        })
    }

    /// Blocks for GPU readback on the rendering worker. GPUI expects tightly packed BGRA with straight alpha.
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
        let mut pixels = gpu.render(viewport, size, MODEL_SAMPLES, Color::TRANSPARENT, |pass| {
            gpu.bind(&self.pipeline, pass, &data);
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
