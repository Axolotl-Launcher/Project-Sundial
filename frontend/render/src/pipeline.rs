// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Both scene types use one atlas and one per-frame uniform buffer.
use super::{COLOR, DEPTH, Gpu};
use wgpu::*;

pub(super) struct Pipeline {
    pipeline: RenderPipeline,
    bindings: BindGroup,
    uniforms: Buffer,
}

pub(super) fn atlas_height(width: u32, bytes: usize, limit: u32) -> Option<u32> {
    let stride = (width as usize).checked_mul(4)?;
    if width == 0 || width > limit || bytes == 0 || !bytes.is_multiple_of(stride) {
        return None;
    }
    u32::try_from(bytes / stride)
        .ok()
        .filter(|height| *height <= limit)
}

/// Named back-face mode so callers cannot swap it with `translucent`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Culling {
    Back,
    None,
}

impl Gpu {
    pub(super) fn model_pipeline(&self, layout: VertexBufferLayout<'_>) -> RenderPipeline {
        self.model_pipeline
            .get_or_init(|| {
                self.pipeline(
                    include_wgsl!("shaders/model.wgsl"),
                    layout,
                    super::MODEL_SAMPLES,
                    false,
                    Culling::None,
                )
            })
            .clone()
    }

    fn atlas(&self, width: u32, rgba: &[u8]) -> Option<TextureView> {
        let limit = self.device.limits().max_texture_dimension_2d;
        let Some(height) = atlas_height(width, rgba.len(), limit) else {
            tracing::warn!(
                width,
                bytes = rgba.len(),
                limit,
                "Invalid RGBA atlas dimensions"
            );
            return None;
        };
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&TextureDescriptor {
            label: Some("3D atlas"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.queue.write_texture(
            texture.as_image_copy(),
            rgba,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            size,
        );
        Some(texture.create_view(&TextureViewDescriptor::default()))
    }

    pub fn pipeline(
        &self,
        shader: ShaderModuleDescriptor<'_>,
        layout: VertexBufferLayout<'_>,
        samples: u32,
        translucent: bool,
        culling: Culling,
    ) -> RenderPipeline {
        let module = self.device.create_shader_module(shader);
        self.device
            .create_render_pipeline(&RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: VertexState {
                    module: &module,
                    entry_point: Some("vertex"),
                    buffers: &[Some(layout)],
                    compilation_options: PipelineCompilationOptions::default(),
                },
                primitive: PrimitiveState {
                    topology: PrimitiveTopology::TriangleStrip,
                    front_face: FrontFace::Cw,
                    cull_mode: match culling {
                        Culling::Back => Some(Face::Back),
                        Culling::None => None,
                    },
                    ..PrimitiveState::default()
                },
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(!translucent),
                    depth_compare: Some(CompareFunction::Less),
                    stencil: StencilState::default(),
                    bias: DepthBiasState::default(),
                }),
                multisample: MultisampleState {
                    count: samples,
                    ..MultisampleState::default()
                },
                fragment: Some(FragmentState {
                    module: &module,
                    entry_point: Some("fragment"),
                    compilation_options: PipelineCompilationOptions::default(),
                    targets: &[Some(ColorTargetState {
                        format: COLOR,
                        blend: translucent.then_some(BlendState::ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    pub fn bind_atlas<T: bytemuck::Pod>(
        &self,
        pipeline: RenderPipeline,
        width: u32,
        pixels: &[u8],
    ) -> Option<Pipeline> {
        let atlas = self.atlas(width, pixels)?;
        let uniforms = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size: size_of::<T>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&atlas),
                },
            ],
        });
        Some(Pipeline {
            pipeline,
            bindings,
            uniforms,
        })
    }

    pub fn bind<T: bytemuck::Pod>(&self, pipeline: &Pipeline, pass: &mut RenderPass<'_>, data: &T) {
        self.queue
            .write_buffer(&pipeline.uniforms, 0, bytemuck::bytes_of(data));
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &pipeline.bindings, &[]);
    }
}
