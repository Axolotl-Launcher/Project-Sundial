// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only inputs for the cubiomes registry. Only the worker interprets
//! climate parameters, biome tags and structure placement.

mod resources;

use super::{
    Dimension, Feature, InvalidSlice, World,
    query::{Query, QueryError},
    version_code,
};
use axlauncher_storage::DataDir;
use axlauncher_worker::seed_map::{PackSnapshot, Renderer as Worker};
use serde::Deserialize;
use serde_json::Value;
use std::{io, path::PathBuf, sync::Arc};

#[derive(Deserialize)]
pub struct PackBiome {
    pub id: u8,
    pub name: String,
    pub color: u32,
    dimensions: u8,
}

#[derive(Deserialize)]
pub struct PackStructure {
    pub name: String,
    pub estimated: bool,
    dimensions: u8,
}

#[derive(Deserialize)]
struct Catalog {
    biomes: Vec<PackBiome>,
    structures: Vec<PackStructure>,
    possible: Vec<u8>,
    warnings: u32,
}

/// An imported world can have a more precise data version than the map selector.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SavedGenerator {
    pub data_version: Option<i32>,
    pub dimensions: Option<Value>,
}

impl SavedGenerator {
    // These patch releases changed the overlay format within one engine preset.
    pub(super) fn resource_version(&self, version: i32) -> i32 {
        match (version, self.data_version) {
            (12106, Some(4438..4554)) => 12107,
            (12000, Some(3698..3837)) => 12003,
            (12000, Some(3578..3698)) => 12002,
            _ => version,
        }
    }
}

/// The snapshot and its numeric IDs must always be installed together.
pub struct DataPacks {
    paths: Vec<PathBuf>,
    saved: SavedGenerator,
    catalog: Catalog,
    snapshot: PackSnapshot,
    version: i32,
    large: bool,
}

fn active(mask: u8, dimension: Dimension) -> bool {
    mask & (1 << (dimension as i32 + 1)) != 0
}

impl DataPacks {
    // no-trace: iterates the compiled catalog without querying the worker.
    pub fn placed_biomes(&self) -> impl Iterator<Item = &PackBiome> {
        self.catalog.biomes.iter().filter(|b| b.dimensions != 0)
    }

    // no-trace: checks dimension flags in the cached structure list.
    pub fn has_structures(&self) -> bool {
        self.catalog.structures.iter().any(|s| s.dimensions != 0)
    }

    /// Includes vanilla IDs still reachable from each dimension's biome source.
    // no-trace: tests a single bit in the cached biome table.
    pub fn possible(&self, id: u8, dimension: Dimension) -> bool {
        self.catalog
            .possible
            .get(usize::from(id))
            .is_some_and(|&mask| active(mask, dimension))
    }

    // no-trace: picks a dimension from in-memory biome flags.
    pub fn home(&self, id: u8, preferred: Dimension) -> Option<Dimension> {
        [
            preferred,
            Dimension::Overworld,
            Dimension::Nether,
            Dimension::End,
        ]
        .into_iter()
        .find(|&dimension| self.possible(id, dimension))
    }

    // no-trace: looks up a label and color in the immutable catalog.
    pub fn definition(&self, id: u8) -> Option<&PackBiome> {
        self.catalog.biomes.iter().find(|entry| entry.id == id)
    }

    // no-trace: filters the cached biome list for the picker.
    pub fn biomes(&self, dimension: Dimension) -> impl Iterator<Item = &PackBiome> {
        self.catalog
            .biomes
            .iter()
            .filter(move |b| active(b.dimensions, dimension))
    }

    // no-trace: enumerates local structure IDs for display.
    pub fn features(&self, dimension: Dimension) -> impl Iterator<Item = Feature> + '_ {
        self.catalog
            .structures
            .iter()
            .enumerate()
            .filter(move |(_, s)| active(s.dimensions, dimension))
            .map(|(i, _)| Feature::DataPack(i as u16))
    }

    // no-trace: resolves a marker's index in the existing catalog.
    pub fn structure(&self, kind: Feature) -> Option<&PackStructure> {
        match kind {
            Feature::DataPack(index) => self.catalog.structures.get(usize::from(index)),
            _ => None,
        }
    }

    /// These correspond to DataPackWarnings in cubiomes/datapack.h.
    // no-trace: reads the prediction flags from the import result.
    pub fn estimated(&self) -> bool {
        self.catalog.warnings & 3 != 0
    }

    // no-trace: reads the resource warnings from the import result.
    pub fn incomplete(&self) -> bool {
        self.catalog.warnings & !3 != 0
    }

    // no-trace: derives display names from stored paths without filesystem access.
    pub fn names(&self) -> impl ExactSizeIterator<Item = std::borrow::Cow<'_, str>> {
        self.paths
            .iter()
            .map(|path| path.file_name().unwrap_or_default().to_string_lossy())
    }

    /// Re-read the stack in order. Adding the same pack again promotes it
    /// to highest priority without duplicating its additive biome tags.
    pub async fn add(&self, root: &DataDir, path: PathBuf) -> Result<Arc<Self>, String> {
        let query = Query::start("seed_map.data_packs");
        let mut paths = self.paths.clone();
        paths.retain(|other| other != &path);
        paths.push(path);
        let result = compile(
            root,
            &paths,
            self.version,
            self.large,
            self.saved.clone(),
            &query,
        )
        .await;
        require_pack(query, result)
    }

    // no-trace: compares the cached generator settings before reuse.
    pub fn matches(&self, version: &str, large: bool) -> bool {
        version_code(version) == Some(self.version) && large == self.large
    }

    pub(super) fn snapshot(&self, world: World) -> Result<&PackSnapshot, InvalidSlice> {
        if self.version != world.version || self.large != world.large_biomes {
            return Err(InvalidSlice::Version);
        }
        Ok(&self.snapshot)
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub(super) type PackResult<T> = Result<T, (QueryError, String)>;

pub(super) fn invalid_input(reason: impl ToString) -> (QueryError, String) {
    (QueryError::InvalidInput, reason.to_string())
}

// An empty selection is normal for a world but rejects a manual import.
fn require_pack(
    query: Query,
    result: PackResult<Option<Arc<DataPacks>>>,
) -> Result<Arc<DataPacks>, String> {
    let result = result.and_then(|packs| {
        packs.ok_or_else(|| invalid_input("No seed map resources in this data pack"))
    });
    query
        .record_outcome(result, |(kind, _)| *kind)
        .map_err(|(_, message)| message)
}

/// Load in increasing priority order. This includes archive and worker I/O,
/// so callers should run the future on a background executor.
pub async fn load(
    root: &DataDir,
    paths: &[PathBuf],
    version: &str,
    large: bool,
) -> Result<Arc<DataPacks>, String> {
    let query = Query::start("seed_map.data_packs");
    let result = load_with_generator(
        root,
        paths,
        version,
        large,
        SavedGenerator::default(),
        &query,
    )
    .await;
    require_pack(query, result)
}

pub(super) async fn load_with_generator(
    root: &DataDir,
    paths: &[PathBuf],
    version: &str,
    large: bool,
    saved: SavedGenerator,
    query: &Query,
) -> PackResult<Option<Arc<DataPacks>>> {
    let version = version_code(version)
        .filter(|&v| v >= 11800)
        .ok_or_else(|| invalid_input("World generation data packs require Java 1.18 or newer"))?;
    compile(root, paths, version, large, saved, query).await
}

async fn compile(
    root: &DataDir,
    paths: &[PathBuf],
    version: i32,
    large: bool,
    saved: SavedGenerator,
    query: &Query,
) -> PackResult<Option<Arc<DataPacks>>> {
    let Some((snapshot, catalog)) = prepare(root, paths, version, large, &saved, query).await?
    else {
        return Ok(None);
    };
    Ok(Some(Arc::new(DataPacks {
        paths: paths.to_vec(),
        saved,
        version,
        large,
        snapshot,
        catalog,
    })))
}

async fn prepare(
    root: &DataDir,
    paths: &[PathBuf],
    version: i32,
    large: bool,
    saved: &SavedGenerator,
    query: &Query,
) -> PackResult<Option<(PackSnapshot, Catalog)>> {
    let unavailable = |message| (QueryError::Unavailable, message);
    let reply = |e: serde_json::Error| (QueryError::InvalidReply, e.to_string());
    let (index, selectors) =
        resources::index(paths, version, saved.resource_version(version)).map_err(invalid_input)?;
    let worker = Worker::acquire(0).map_err(unavailable)?;
    let layout = if let Some(request) = selectors {
        let result = worker
            .call_traced(root, request, &query.scope)
            .await
            .map_err(unavailable)?;
        Some(serde_json::from_value(result).map_err(reply)?)
    } else {
        None
    };
    let Some(contents) = index
        .read(layout, saved.dimensions.clone())
        .map_err(invalid_input)?
    else {
        return Ok(None);
    };
    let (snapshot, metadata) = worker
        .prepare_pack(root, version, i32::from(large), contents, &query.scope)
        .await
        .map_err(unavailable)?;
    Ok(Some((
        snapshot,
        serde_json::from_value(metadata).map_err(reply)?,
    )))
}
