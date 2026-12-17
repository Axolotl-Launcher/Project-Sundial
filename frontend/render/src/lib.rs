// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Offscreen rendering shared by desktop views. All GPU work runs on background tasks.
mod model;
mod pipeline;
pub mod structure;
mod target;
pub mod voxel;
pub use model::{MAX_JOINTS, Model, Pose, Quad};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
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

static GPU: OnceLock<Gpu> = OnceLock::new();
enum Startup {
    Idle,
    Opening,
    RetryAfter(Instant),
}

static STARTUP: Mutex<Startup> = Mutex::new(Startup::Idle);
const OPEN_TIMEOUT: Duration = Duration::from_secs(3);
const OPEN_COOLDOWN: Duration = Duration::from_secs(30);

impl Gpu {
    async fn open(allow_cpu: bool) -> Result<Self, String> {
        let instance = Instance::default();
        let adapter = instance
            .request_adapter(&RequestAdapterOptions::default())
            .await
            .map_err(|error| error.to_string())?;
        let info = adapter.get_info();
        #[cfg(test)]
        eprintln!("Adapter: {} ({:?})", info.name, info.backend);
        if info.device_type == DeviceType::Cpu && !allow_cpu {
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
        GPU.get().filter(|gpu| !gpu.failed.load(Ordering::Relaxed))
    }

    fn render(
        &self,
        viewport: &mut Viewport,
        size: [u32; 2],
        samples: u32,
        clear: Color,
        draw: impl FnOnce(&mut RenderPass<'_>),
    ) -> Option<Vec<u8>> {
        let pixels = viewport.with_target(&self.device, size, samples, |target| {
            target.render(&self.device, &self.queue, clear, draw)
        })?;
        Gpu::active()?;
        Some(pixels)
    }

    fn vertices<T: bytemuck::Pod>(&self, values: &[T]) -> Option<(Buffer, u32)> {
        let limit = self.device.limits().max_buffer_size;
        let count = vertex_count(values.len(), size_of::<T>(), limit)?;
        let buffer = self.device.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(values),
            usage: BufferUsages::VERTEX,
        });
        Some((buffer, count))
    }
}

fn vertex_count(len: usize, stride: usize, limit: u64) -> Option<u32> {
    let count = u32::try_from(len).ok();
    let bytes = (len as u64)
        .checked_mul(stride as u64)
        .and_then(|size| size.checked_next_multiple_of(COPY_BUFFER_ALIGNMENT));
    if len == 0 || count.is_none() || bytes.is_none_or(|size| size > limit) {
        tracing::warn!(len, stride, limit, "Invalid 3D vertex buffer size");
        return None;
    }
    count
}

fn discover_device(allow_cpu: bool) {
    let (sender, receiver) = mpsc::channel();
    let task = std::thread::Builder::new()
        .name("gpu-init".into())
        .spawn(move || {
            finish_startup(pollster::block_on(Gpu::open(allow_cpu)));
            if sender.send(()).is_err() {
                tracing::debug!("GPU discovery finished after the worker stopped waiting");
            }
        });
    if let Err(error) = task {
        finish_startup(Err(error.to_string()));
        return;
    }
    match receiver.recv_timeout(OPEN_TIMEOUT) {
        Ok(()) => {}
        Err(mpsc::RecvTimeoutError::Timeout) => {
            tracing::warn!("GPU discovery timed out, using software rendering");
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            finish_startup(Err("GPU discovery thread stopped".into()));
        }
    }
}

// Keep one discovery in flight even if the requesting worker has already fallen back.
fn finish_startup(result: Result<Gpu, String>) {
    let mut state = STARTUP.lock().unwrap_or_else(|error| error.into_inner());
    match result {
        Ok(gpu) => {
            GPU.get_or_init(|| gpu);
            *state = Startup::Idle;
        }
        Err(error) => {
            *state = Startup::RetryAfter(Instant::now() + OPEN_COOLDOWN);
            tracing::warn!(%error, "Using software rendering for 3D views");
        }
    }
}

/// A retained viewport. Move it into one background job at a time and return it with the frame.
#[derive(Default)]
pub struct Viewport {
    target: Option<Target>,
}

impl Viewport {
    /// Call on a render worker. Only the first caller waits for discovery, for at most three seconds.
    pub fn initialize_on_worker() -> bool {
        Self::initialize(false)
    }

    /// Allow a software Vulkan adapter for headless rendering tests.
    #[cfg(feature = "gpu-tests")]
    pub fn initialize_for_test() -> bool {
        Self::initialize(true)
    }

    fn initialize(allow_cpu: bool) -> bool {
        if GPU.get().is_some() {
            return Self::available();
        }
        let Ok(mut state) = STARTUP.try_lock() else {
            return Self::available();
        };
        if GPU.get().is_some()
            || matches!(*state, Startup::Opening)
            || matches!(*state, Startup::RetryAfter(deadline) if Instant::now() < deadline)
        {
            return Self::available();
        }
        *state = Startup::Opening;
        drop(state);
        discover_device(allow_cpu);
        Self::available()
    }

    /// Query the current device without starting or waiting for initialization.
    pub fn available() -> bool {
        Gpu::active().is_some()
    }

    fn with_target(
        &mut self,
        device: &Device,
        size: [u32; 2],
        samples: u32,
        render: impl FnOnce(&mut Target) -> Result<Vec<u8>, String>,
    ) -> Option<Vec<u8>> {
        if self
            .target
            .as_ref()
            .is_none_or(|target| !target.matches(size, samples))
        {
            self.target = Target::new(device, size, samples);
        }
        let mut target = self.target.take()?;
        // A timed-out map may still complete. Only recycle a successfully unmapped buffer.
        let pixels = render(&mut target)
            .map_err(|error| {
                tracing::warn!(%error, "Discarding 3D target after readback failure");
            })
            .ok()?;
        self.target = Some(target);
        Some(pixels)
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/render/src/lib.rs"]
mod tests;
