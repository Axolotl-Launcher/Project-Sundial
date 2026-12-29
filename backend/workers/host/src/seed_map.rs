// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cubiomes uses the same verified image and request lifetime as other workers.

mod scope;
pub use crate::limits::MAX_SNAPSHOT_BYTES;
pub use scope::QueryScope;

use crate::{Event, Image, Service, WorkerKind};
use axlauncher_observability::{Metrics, Outcome, metric};
use axlauncher_storage::{DataDir, WorkerLibrary};
use std::{
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicI32, Ordering},
    },
};

pub(crate) const IMAGE: Image = Image::new(
    WorkerLibrary::SeedMap,
    include_bytes!(env!("AXLAUNCHER_SEED_MAP_IMAGE")),
);
// The C worker processes requests serially. Independent slots bound parallel tile work.
pub const LANES: usize = 3;
static WORKERS: OnceLock<[Service<Reply>; LANES]> = OnceLock::new();

pub(crate) fn configure(executable: Result<PathBuf, String>) {
    WORKERS.get_or_init(|| {
        std::array::from_fn(|_| Service::new(WorkerKind::SeedMap, IMAGE, executable.clone()))
    });
}

pub(crate) fn close() {
    for worker in WORKERS.get().into_iter().flatten() {
        worker.close();
    }
}

pub(crate) fn reap() {
    for worker in WORKERS.get().into_iter().flatten() {
        worker.close_and_wait();
    }
}

/// An immutable snapshot. Workers cache the last key they successfully compiled.
pub struct PackSnapshot {
    key: i32,
    contents: serde_json::Value,
}

#[derive(serde::Serialize)]
struct PackedTile<'a> {
    #[serde(flatten)]
    tile: &'a Tile,
    pack: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    snapshot: Option<&'a serde_json::Value>,
}

#[derive(serde::Serialize)]
pub struct Tile {
    // JSON numbers in cJSON cannot represent every Java long.
    pub seed: String,
    /// Cubiomes generator flags; bit 0 selects Large Biomes.
    pub flags: i32,
    pub feature: u32,
    pub markers_only: bool,
    /// Narrow a discovery request while keeping the whole weighted set in the draw.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack_structure: Option<u16>,
    pub version: i32,
    pub dimension: i32,
    pub x: i32,
    pub z: i32,
    pub scale: i32,
    pub width: i32,
    pub height: i32,
    pub elevation: i32,
    pub terrain: bool,
    pub contours: bool,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Reply {
    Tile {
        pixels: String,
        markers: Vec<[i32; 4]>,
    },
    Details {
        details: serde_json::Value,
    },
    Result {
        result: serde_json::Value,
    },
}

pub struct Renderer {
    worker: &'static Service<Reply>,
    _lease: crate::Lease<'static, Reply>,
}

impl Renderer {
    pub fn acquire(lane: usize) -> Result<Self, String> {
        let worker = WORKERS
            .get()
            .and_then(|workers| workers.get(lane))
            .ok_or("Seed map worker is unavailable")?;
        Ok(Self {
            worker,
            _lease: worker.hold(),
        })
    }

    async fn traced(
        &self,
        data: &DataDir,
        command: impl serde::Serialize,
        parent: &QueryScope,
    ) -> Result<Reply, String> {
        let (trace, guard) = parent.begin_request();
        let result = match self.worker.request_traced(data, command, Some(trace)) {
            Ok(request) => receive(request).await,
            Err(error) => Err(error),
        };
        Metrics::global()
            .histogram(metric::WORKER_REQUEST_DURATION)
            .observe(guard.elapsed());
        if result.is_ok() {
            guard.success();
        } else {
            guard.record_error("worker_unavailable");
            guard.finish(Outcome::Failure);
        }
        result
    }

    pub async fn details(
        &self,
        data: &DataDir,
        command: serde_json::Value,
        parent: &QueryScope,
    ) -> Result<serde_json::Value, String> {
        match self.traced(data, command, parent).await? {
            Reply::Details { details } => Ok(details),
            _ => Err("Expected structure details".into()),
        }
    }

    /// Runs a named operation such as `profile`, `ores`, `loot`, `underground` or `chunk`.
    pub async fn call(
        &self,
        data: &DataDir,
        command: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match receive(self.worker.request(data, command)?).await? {
            Reply::Result { result } => Ok(result),
            _ => Err("Expected a seed map result".into()),
        }
    }

    /// Load and validate a snapshot before changing any map state.
    pub async fn prepare_pack(
        &self,
        data: &DataDir,
        version: i32,
        flags: i32,
        contents: serde_json::Value,
        parent: &QueryScope,
    ) -> Result<(PackSnapshot, serde_json::Value), String> {
        static NEXT: AtomicI32 = AtomicI32::new(1);
        let key = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |i| i.checked_add(1))
            .map_err(|_| "Exhausted seed map profile IDs")?;
        let mut command = serde_json::json!({
            "op": "data_pack", "seed": "0", "dimension": 0,
            "version": version, "flags": flags, "pack": key
        });
        command["snapshot"] = contents;
        let reply = self.traced(data, &command, parent).await?;
        let Reply::Result { result } = reply else {
            return Err("Expected data pack metadata".into());
        };
        if let Some(message) = result["error"].as_str() {
            return Err(message.to_owned());
        }
        let contents = command["snapshot"].take();
        Ok((PackSnapshot { key, contents }, result))
    }

    pub async fn call_traced(
        &self,
        data: &DataDir,
        command: serde_json::Value,
        parent: &QueryScope,
    ) -> Result<serde_json::Value, String> {
        match self.traced(data, command, parent).await? {
            Reply::Result { result } => Ok(result),
            _ => Err("Expected a seed map result".into()),
        }
    }

    async fn tile_request(
        &self,
        data: &DataDir,
        command: &PackedTile<'_>,
        parent: Option<&QueryScope>,
    ) -> Result<Reply, String> {
        match parent {
            Some(parent) => self.traced(data, command, parent).await,
            None => receive(self.worker.request(data, command)?).await,
        }
    }

    /// Each tile carries interleaved red, green, blue and biome ID bytes.
    pub async fn render(
        &self,
        data: &DataDir,
        tile: Tile,
        pack: Option<&PackSnapshot>,
    ) -> Result<(Vec<u8>, Vec<[i32; 4]>), String> {
        self.render_traced(data, tile, pack, None).await
    }

    pub async fn render_traced(
        &self,
        data: &DataDir,
        tile: Tile,
        pack: Option<&PackSnapshot>,
        parent: Option<&QueryScope>,
    ) -> Result<(Vec<u8>, Vec<[i32; 4]>), String> {
        let mut command = PackedTile {
            tile: &tile,
            pack: pack.map_or(0, |p| p.key),
            snapshot: None,
        };
        let mut reply = self.tile_request(data, &command, parent).await?;
        // A lane can restart or switch between two maps at any point.
        // Resend the resources and the tile in one atomic request.
        if let Some(pack) = pack
            && matches!(&reply, Reply::Result { result } if result["need_pack"] == true)
        {
            command.snapshot = Some(&pack.contents);
            reply = self.tile_request(data, &command, parent).await?;
        }
        let Reply::Tile { pixels, markers } = reply else {
            return Err("Expected a map tile".into());
        };
        Ok((
            hex::decode(pixels).map_err(|error| error.to_string())?,
            markers,
        ))
    }
}

async fn receive(mut request: crate::Request<Reply>) -> Result<Reply, String> {
    let mut tile_reply = None;
    loop {
        match request.next().await {
            Some(Event::Reply(reply)) => tile_reply = Some(reply),
            Some(Event::Finished(result)) => {
                result?;
                return tile_reply.ok_or_else(|| "Missing seed map reply".into());
            }
            Some(Event::Disconnected) | None => {
                return Err("Seed map worker disconnected".into());
            }
        }
    }
}
