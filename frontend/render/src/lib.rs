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
const MODEL_SAMPLES: u32 = 4;

struct Gpu {
    device: Device,
    queue: Queue,
    failed: Arc<AtomicBool>,
    model_pipeline: OnceLock<RenderPipeline>,
}

enum DeviceState {
    Idle,
    Opening,
    Ready { gpu: Arc<Gpu>, last_used: Instant },
    RetryAfter(Instant),
}

static GPU: Mutex<DeviceState> = Mutex::new(DeviceState::Idle);
const OPEN_TIMEOUT: Duration = Duration::from_secs(3);
const OPEN_COOLDOWN: Duration = Duration::from_secs(30);
const IDLE_TIMEOUT: Duration = Duration::from_secs(5);

impl DeviceState {
    fn active(&mut self) -> Option<Arc<Gpu>> {
        let Self::Ready { gpu, last_used } = self else {
            return None;
        };
        *last_used = Instant::now();
        (!gpu.failed.load(Ordering::Relaxed)).then(|| gpu.clone())
    }

    fn is_idle(&self, now: Instant) -> bool {
        // A stationary scene can retain device-specific resources without drawing frames.
        matches!(self, Self::Ready { gpu, last_used }
            if Arc::strong_count(gpu) == 1 && now.duration_since(*last_used) >= IDLE_TIMEOUT)
    }
}

fn monitor_device(device: &Device) -> Arc<AtomicBool> {
    let failed = Arc::new(AtomicBool::new(false));
    let lost = failed.clone();
    device.set_device_lost_callback(move |reason, message| {
        lost.store(true, Ordering::Relaxed);
        if reason != DeviceLostReason::Destroyed {
            tracing::warn!(?reason, %message, "3D device lost");
        }
    });
    let invalid = failed.clone();
    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        invalid.store(true, Ordering::Relaxed);
        tracing::error!(%error, "3D renderer failed");
    }));
    failed
}

impl Gpu {
    async fn open(allow_cpu: bool) -> Result<Self, String> {
        let mut backends = Instance::enabled_backend_features()
            & (Backends::VULKAN | Backends::METAL | Backends::DX12 | Backends::GL);
        // Avoid loading both Windows driver stacks when Vulkan can render the scene.
        if backends.contains(Backends::VULKAN | Backends::DX12) {
            match Self::open_with(Backends::VULKAN, allow_cpu).await {
                Ok(gpu) => return Ok(gpu),
                Err(error) => tracing::debug!(%error, "Trying remaining 3D backends"),
            }
            backends.remove(Backends::VULKAN);
        }
        Self::open_with(backends, allow_cpu).await
    }

    async fn open_with(backends: Backends, allow_cpu: bool) -> Result<Self, String> {
        let mut descriptor = InstanceDescriptor::new_without_display_handle();
        descriptor.backends = backends;
        let instance = Instance::new(descriptor);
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
        let failed = monitor_device(&device);
        tracing::info!(adapter = %info.name, backend = ?info.backend, "3D renderer ready");
        Ok(Self {
            device,
            queue,
            failed,
            model_pipeline: OnceLock::new(),
        })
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

    fn create_target(&self, size: [u32; 2], samples: u32) -> Option<Target> {
        Target::new(&self.device, size, samples)
    }

    fn render_target(
        &self,
        target: &mut Target,
        clear: Color,
        draw: impl FnOnce(&mut RenderPass<'_>),
    ) -> Result<Vec<u8>, String> {
        target.render(&self.device, &self.queue, clear, draw)
    }
}

fn active_gpu() -> Option<Arc<Gpu>> {
    GPU.lock()
        .unwrap_or_else(|error| error.into_inner())
        .active()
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
        .name("gpu-device".into())
        .spawn(move || {
            let result = pollster::block_on(Gpu::open(allow_cpu));
            let opened = result.is_ok();
            finish_startup(result);
            if sender.send(()).is_err() {
                tracing::debug!("GPU discovery finished after the worker stopped waiting");
            }
            if opened {
                release_when_idle();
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
    let mut state = GPU.lock().unwrap_or_else(|error| error.into_inner());
    *state = match result {
        Ok(gpu) => DeviceState::Ready {
            gpu: Arc::new(gpu),
            last_used: Instant::now(),
        },
        Err(error) => {
            tracing::warn!(%error, "Using software rendering for 3D views");
            DeviceState::RetryAfter(Instant::now() + OPEN_COOLDOWN)
        }
    };
}

// Destroy the device on the discovery thread, outside the lock and off the UI thread.
fn release_when_idle() {
    loop {
        std::thread::sleep(IDLE_TIMEOUT);
        let mut state = GPU.lock().unwrap_or_else(|error| error.into_inner());
        if !state.is_idle(Instant::now()) {
            continue;
        }
        let idle = std::mem::replace(&mut *state, DeviceState::Idle);
        drop(state);
        drop(idle);
        tracing::info!("Released idle 3D renderer");
        return;
    }
}

/// A retained viewport. Move it into one background job at a time and return it with the frame.
#[derive(Default)]
pub struct Viewport {
    target: Option<Target>,
    gpu: Option<Arc<Gpu>>,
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
        let mut state = GPU.lock().unwrap_or_else(|error| error.into_inner());
        match *state {
            DeviceState::Ready { .. } => return state.active().is_some(),
            DeviceState::Opening => return false,
            DeviceState::RetryAfter(deadline) if Instant::now() < deadline => return false,
            DeviceState::Idle | DeviceState::RetryAfter(_) => *state = DeviceState::Opening,
        }
        drop(state);
        discover_device(allow_cpu);
        Self::available()
    }

    /// Query the current device without starting or waiting for initialization.
    pub fn available() -> bool {
        let state = GPU.lock().unwrap_or_else(|error| error.into_inner());
        matches!(&*state, DeviceState::Ready { gpu, .. } if !gpu.failed.load(Ordering::Relaxed))
    }

    fn with_target(
        &mut self,
        gpu: &Arc<Gpu>,
        size: [u32; 2],
        samples: u32,
        render: impl FnOnce(&mut Target) -> Result<Vec<u8>, String>,
    ) -> Option<Vec<u8>> {
        if self
            .target
            .as_ref()
            .is_none_or(|target| !target.matches(size, samples))
        {
            self.target = gpu.create_target(size, samples);
            self.gpu = self.target.as_ref().map(|_| gpu.clone());
        }
        let mut target = self.target.take()?;
        // A timed-out map may still complete. Only recycle a successfully unmapped buffer.
        let pixels = render(&mut target)
            .map_err(|error| {
                tracing::warn!(%error, "Discarding 3D target after readback failure");
            })
            .inspect_err(|_| self.gpu = None)
            .ok()?;
        self.target = Some(target);
        Some(pixels)
    }

    fn render(
        &mut self,
        gpu: &Arc<Gpu>,
        size: [u32; 2],
        samples: u32,
        clear: Color,
        draw: impl FnOnce(&mut RenderPass<'_>),
    ) -> Option<Vec<u8>> {
        let pixels = self.with_target(gpu, size, samples, |target| {
            gpu.render_target(target, clear, draw)
        })?;
        (!gpu.failed.load(Ordering::Relaxed)).then_some(pixels)
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/render/src/lib.rs"]
mod tests;
