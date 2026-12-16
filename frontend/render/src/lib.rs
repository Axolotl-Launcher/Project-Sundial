// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Offscreen rendering shared by desktop views. All GPU work runs on background tasks.
mod model;
mod pipeline;
mod target;
pub use model::{Model, Pose, Quad};
use std::sync::{
    Arc, LazyLock,
    atomic::{AtomicBool, Ordering},
};
use target::Target;
use wgpu::util::DeviceExt;
use wgpu::*;

const COLOR: TextureFormat = TextureFormat::Bgra8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;

struct Gpu {
    device: Device,
    queue: Queue,
    failed: Arc<AtomicBool>,
}

static GPU: LazyLock<Option<Gpu>> = LazyLock::new(|| {
    pollster::block_on(Gpu::open())
        .map_err(|error| {
            tracing::warn!(%error, "Using software rendering for 3D views");
        })
        .ok()
});

impl Gpu {
    async fn open() -> Result<Self, String> {
        let instance = Instance::default();
        let adapter = instance
            .request_adapter(&RequestAdapterOptions::default())
            .await
            .map_err(|error| error.to_string())?;
        let info = adapter.get_info();
        #[cfg(test)]
        eprintln!("Adapter: {} ({:?})", info.name, info.backend);
        if info.device_type == DeviceType::Cpu {
            return Err("No hardware adapter available".into());
        }
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .map_err(|error| error.to_string())?;
        let failed = Arc::new(AtomicBool::new(false));
        let lost = failed.clone();
        device.set_device_lost_callback(move |reason, message| {
            lost.store(true, Ordering::Relaxed);
            tracing::warn!(?reason, %message, "3D device lost");
        });
        let invalid = failed.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            invalid.store(true, Ordering::Relaxed);
            tracing::error!(%error, "3D renderer failed");
        }));
        tracing::info!(adapter = %info.name, backend = ?info.backend, "3D renderer ready");
        Ok(Self {
            device,
            queue,
            failed,
        })
    }

    fn active() -> Option<&'static Self> {
        GPU.as_ref()
            .filter(|gpu| !gpu.failed.load(Ordering::Relaxed))
    }

    fn buffer<T: bytemuck::Pod>(&self, values: &[T], usage: BufferUsages) -> Buffer {
        self.device.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(values),
            usage,
        })
    }
}

/// A retained viewport. Move it into one background job at a time and return it with the frame.
#[derive(Default)]
pub struct Viewport {
    target: Option<Target>,
}

impl Viewport {
    /// Probe lazily on a worker thread so opening the launcher never initializes a second device.
    pub fn available() -> bool {
        Gpu::active().is_some()
    }

    fn render(
        &mut self,
        size: [u32; 2],
        samples: u32,
        clear: Color,
        draw: impl FnOnce(&mut RenderPass<'_>),
    ) -> Option<Vec<u8>> {
        let gpu = Gpu::active()?;
        if self
            .target
            .as_ref()
            .is_none_or(|target| !target.matches(size, samples))
        {
            self.target = Target::new(gpu, size, samples);
        }
        let result = self.target.as_mut()?.render(gpu, clear, draw);
        if let Err(error) = &result {
            gpu.failed.store(true, Ordering::Relaxed);
            tracing::warn!(%error, "3D readback failed, switching to software rendering");
        }
        Gpu::active()?;
        result.ok()
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/render/src/lib.rs"]
mod tests;
