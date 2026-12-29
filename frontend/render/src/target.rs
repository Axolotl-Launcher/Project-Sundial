// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Reuse attachments and a single aligned staging buffer until the viewport changes.
use super::{COLOR, DEPTH};
use std::{sync::mpsc, time::Duration};
use wgpu::*;

/// Timeout for reading from a render target.
const READ_TIMEOUT: std::time::Duration = Duration::from_secs(3);
/// Timeout for receiving from a render target.
const RECV_TIMEOUT: std::time::Duration = Duration::from_secs(1);

pub(super) struct Target {
    size: Extent3d,
    samples: u32,
    color: Texture,
    output: TextureView,
    multisample: Option<TextureView>,
    depth: TextureView,
    staging: Buffer,
    stride: u32,
}

pub(super) fn readback_layout(width: u32, height: u32, limits: &Limits) -> Option<(u32, u64)> {
    if width.min(height) == 0 {
        tracing::debug!(width, height, "Skipping empty 3D viewport");
        return None;
    }
    if width.max(height) > limits.max_texture_dimension_2d {
        tracing::warn!(
            width,
            height,
            limit = limits.max_texture_dimension_2d,
            "Oversized 3D viewport"
        );
        return None;
    }
    let stride = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let bytes = u64::from(stride) * u64::from(height);
    if bytes > limits.max_buffer_size {
        tracing::warn!(
            bytes,
            limit = limits.max_buffer_size,
            "Oversized 3D readback buffer"
        );
        return None;
    }
    Some((stride, bytes))
}

impl Target {
    pub fn matches(&self, size: [u32; 2], samples: u32) -> bool {
        [self.size.width, self.size.height] == size && self.samples == samples
    }

    pub fn new(device: &Device, [width, height]: [u32; 2], samples: u32) -> Option<Self> {
        let limits = device.limits();
        let (stride, bytes) = readback_layout(width, height, &limits)?;
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let attachment = |format, sample_count, usage| {
            device.create_texture(&TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let color = attachment(COLOR, 1, TextureUsages::COPY_SRC);
        let view = |format| {
            attachment(format, samples, TextureUsages::empty())
                .create_view(&TextureViewDescriptor::default())
        };
        Some(Self {
            size,
            samples,
            output: color.create_view(&TextureViewDescriptor::default()),
            color,
            multisample: (samples > 1).then(|| view(COLOR)),
            depth: view(DEPTH),
            stride,
            staging: device.create_buffer(&BufferDescriptor {
                label: Some("GPUI readback"),
                size: bytes,
                mapped_at_creation: false,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            }),
        })
    }

    pub fn render(
        &mut self,
        device: &Device,
        queue: &Queue,
        clear: Color,
        draw: impl FnOnce(&mut RenderPass<'_>),
    ) -> Result<Vec<u8>, String> {
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: self.multisample.as_ref().unwrap_or(&self.output),
                    resolve_target: self.multisample.as_ref().map(|_| &self.output),
                    depth_slice: None,
                    ops: Operations {
                        load: LoadOp::Clear(clear),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    stencil_ops: None,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Discard,
                    }),
                }),
                ..RenderPassDescriptor::default()
            });
            draw(&mut pass);
        }
        encoder.copy_texture_to_buffer(
            self.color.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &self.staging,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.stride),
                    rows_per_image: None,
                },
            },
            self.size,
        );
        let submission = queue.submit([encoder.finish()]);
        self.read(device, submission)
    }

    fn read(
        &self,
        device: &Device,
        submission: Option<SubmissionIndex>,
    ) -> Result<Vec<u8>, String> {
        let slice = self.staging.slice(..);
        let (sender, receiver) = mpsc::channel();
        slice.map_async(MapMode::Read, move |result| {
            drop(sender.send(result));
        });
        device
            .poll(PollType::Wait {
                submission_index: submission,
                timeout: Some(READ_TIMEOUT),
            })
            .map_err(|error| error.to_string())?;
        receiver
            .recv_timeout(RECV_TIMEOUT)
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| error.to_string())?;
        let row_bytes = self.size.width as usize * 4;
        let mut pixels = Vec::with_capacity(row_bytes * self.size.height as usize);
        for row in mapped.chunks_exact(self.stride as usize) {
            pixels.extend_from_slice(&row[..row_bytes]);
        }
        drop(mapped);
        self.staging.unmap();
        Ok(pixels)
    }
}
