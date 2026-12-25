// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! In-memory Litematic and Sponge documents for the schematic workshop.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
mod nbt;
use nbt::*;

const CHUNK_SIZE: i32 = 16;
const CHUNK_VOLUME: usize = 16 * 16 * 16;
const MAX_CHUNKS: usize = 32_768;
pub const MAX_FILE_SIZE: u64 = 256 * 1024 * 1024;
const MAX_DECOMPRESSED_SIZE: u64 = 512 * 1024 * 1024;
const MAX_VOLUME: usize = 128_000_000;
const MAX_PALETTE_ENTRIES: usize = 1_048_576;
const MAX_EDIT_BLOCKS: usize = 250_000;
const MAX_PRESERVED_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct PreviewBlockState {
    pub name: String,
    pub properties: BTreeMap<String, String>,
}

impl PreviewBlockState {
    fn air() -> Self {
        Self {
            name: "minecraft:air".to_string(),
            properties: BTreeMap::new(),
        }
    }

    pub fn key(&self) -> String {
        if self.properties.is_empty() {
            return self.name.clone();
        }
        let mut key = self.name.clone();
        key.push('[');
        for (index, (name, value)) in self.properties.iter().enumerate() {
            key.extend((index > 0).then_some(','));
            key.push_str(name);
            key.push('=');
            key.push_str(value);
        }
        key.push(']');
        key
    }

    fn is_air(&self) -> bool {
        matches!(
            self.name.as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        )
    }
}

pub enum EditMode {
    Patch,
    Replace { overrides: BTreeMap<String, String> },
}

fn replacement_state(
    source: &PreviewBlockState,
    target: &PreviewBlockState,
    override_source: bool,
) -> PreviewBlockState {
    if override_source {
        let mut state = source.clone();
        state.name = target.name.clone();
        for (key, value) in &target.properties {
            state.properties.insert(key.clone(), value.clone());
        }
        return state;
    }
    let mut state = target.clone();
    for (key, value) in &source.properties {
        if state.properties.contains_key(key) {
            state.properties.insert(key.clone(), value.clone());
        }
    }
    state
}

#[derive(Clone, Debug)]
pub struct PreviewChunkDescriptor {
    pub position: [i32; 3],
    pub non_air_blocks: u32,
}

#[derive(Clone, Debug)]
pub struct PreviewRegion {
    pub id: String,
    pub name: String,
    pub origin: [i32; 3],
    pub size: [u32; 3],
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub block_count: u64,
    pub chunks: Vec<PreviewChunkDescriptor>,
}

#[derive(Clone, Debug)]
pub struct PreviewMaterial {
    pub name: String,
    pub count: u64,
}

#[derive(Clone, Debug)]
pub struct PreviewMetadata<'a> {
    pub modified_at: Option<i64>,
    pub created_at: Option<i64>,
    pub file: &'a str,
    pub description: Option<&'a str>,
    pub name: Option<&'a str>,
    pub author: Option<&'a str>,
    pub format: &'a str,
    pub format_version: i32,
    pub data_version: Option<i32>,
    pub block_count: u64,
    pub entity_count: u64,
    pub block_entity_count: u64,
    pub source_path: &'a str,
}
#[derive(Clone, Debug)]
struct PreviewManifest {
    pub file_name: String,
    pub source_path: String,

    pub format: String,
    pub format_version: i32,
    pub data_version: Option<i32>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub created_at: Option<i64>,
    pub modified_at: Option<i64>,
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub size: [u32; 3],
    pub block_count: u64,
    pub entity_count: u64,
    pub block_entity_count: u64,
    pub palette: Vec<PreviewBlockState>,
    pub materials: Vec<PreviewMaterial>,
    pub regions: Vec<PreviewRegion>,
}

#[derive(Clone, Debug)]
pub struct PreviewBlockEdit {
    pub region_id: String,
    pub position: [i32; 3],
    pub palette_index: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum PreviewTransform {
    RotateClockwise,
    RotateCounterClockwise,
    MirrorX,
    MirrorZ,
}

#[derive(Clone)]
struct PreviewChunk {
    // Transactional session clones share unchanged chunks; edits detach only touched data.
    blocks: Arc<Vec<u32>>,
    non_air_blocks: u32,
}

#[derive(Clone)]
struct SessionRegion {
    manifest: PreviewRegion,
    chunks: HashMap<[i32; 3], PreviewChunk>,
}

#[derive(Clone)]
pub struct PreviewSession {
    manifest: PreviewManifest,
    regions: Vec<SessionRegion>,
    /// NBT that the preview does not model: block entities, entities, scheduled
    /// ticks, region/root metadata and unknown fields. Exports rebuild block
    /// data from the session and carry the rest over.
    preserved: Option<PreservedSchematic>,
}

#[derive(Clone)]
enum PreservedSchematic {
    /// Original Litematic root, minus the block arrays.
    Litematic(Arc<NbtCompound>),
    /// Sponge data normalised to the version 3 shape.
    Sponge(Arc<SpongePreserved>),
}

#[derive(Clone)]
struct SpongePreserved {
    /// Original root minus the block arrays and the entity lists.
    root: NbtCompound,
    /// `{ Pos: double[3], Id, Data }` entries.
    entities: NbtList,
    /// `{ Pos: int[3], Id, Data }` entries.
    block_entities: NbtList,
}

impl SpongePreserved {
    fn schematic_metadata(&self) -> Option<&NbtCompound> {
        self.root
            .compound("Schematic")
            .ok()?
            .compound("Metadata")
            .ok()
    }
}

fn ensure_preserved_within_budget(preserved: &PreservedSchematic) -> Result<(), String> {
    check_preserved_budget(preserved, MAX_PRESERVED_BYTES)
}

fn preserved_size(preserved: &PreservedSchematic) -> u64 {
    match preserved {
        PreservedSchematic::Litematic(root) => compound_size(root),
        PreservedSchematic::Sponge(preserved) => {
            compound_size(&preserved.root)
                + list_size(&preserved.entities)
                + list_size(&preserved.block_entities)
        }
    }
}

fn check_preserved_budget(preserved: &PreservedSchematic, budget: u64) -> Result<(), String> {
    if preserved_size(preserved) > budget {
        return Err(format!(
            "This schematic carries more than {} MiB of block entity, entity, \
             tick or metadata data, which the preview cannot keep in memory",
            budget / (1024 * 1024)
        ));
    }
    Ok(())
}
struct SessionBuilder {
    remaining_chunks: usize,
    palette: Vec<PreviewBlockState>,
    palette_lookup: HashMap<String, u32>,
    material_counts: HashMap<u32, u64>,
    regions: Vec<SessionRegion>,
}

struct ManifestMetadata {
    source_path: String,

    file_name: String,
    format: String,
    format_version: i32,
    data_version: Option<i32>,
    name: Option<String>,
    description: Option<String>,
    author: Option<String>,
    created_at: Option<i64>,
    modified_at: Option<i64>,
    entity_count: u64,
    block_entity_count: u64,
}

const PRESERVED_POSITION_LISTS: [&str; 4] = [
    "Entities",
    "TileEntities",
    "PendingBlockTicks",
    "PendingFluidTicks",
];

/// The source path supplies display metadata only.
pub fn decode(
    input: impl Read,
    path: &Path,
    cancellation: &AtomicBool,
) -> Result<PreviewSession, String> {
    parse_schematic(input, path, Some(cancellation))
}

impl PreviewSession {
    pub fn metadata(&self) -> PreviewMetadata<'_> {
        PreviewMetadata {
            modified_at: self.manifest.modified_at,
            created_at: self.manifest.created_at,
            file: &self.manifest.file_name,
            description: self.manifest.description.as_deref(),
            name: self.manifest.name.as_deref(),
            author: self.manifest.author.as_deref(),
            format: &self.manifest.format,
            format_version: self.manifest.format_version,
            data_version: self.manifest.data_version,
            block_count: self.manifest.block_count,
            entity_count: self.manifest.entity_count,
            block_entity_count: self.manifest.block_entity_count,
            source_path: &self.manifest.source_path,
        }
    }
    pub fn min(&self) -> [i32; 3] {
        self.manifest.min
    }
    pub fn max(&self) -> [i32; 3] {
        self.manifest.max
    }
    pub fn size(&self) -> [u32; 3] {
        self.manifest.size
    }
    pub fn palette(&self) -> &[PreviewBlockState] {
        &self.manifest.palette
    }
    pub fn regions(&self) -> &[PreviewRegion] {
        &self.manifest.regions
    }
    pub fn materials(&self) -> &[PreviewMaterial] {
        &self.manifest.materials
    }

    pub fn block(&self, region: usize, position: [i32; 3]) -> u32 {
        self.regions.get(region).map_or(0, |r| r.block_at(position))
    }
    pub fn chunks(&self, region: usize) -> impl Iterator<Item = ([i32; 3], &[u32])> {
        self.regions
            .get(region)
            .into_iter()
            .flat_map(|r| r.chunks.iter().map(|(at, c)| (*at, c.blocks.as_slice())))
    }
    pub fn edit(
        &self,
        edits: Vec<PreviewBlockEdit>,
        target: Option<PreviewBlockState>,
        mode: EditMode,
    ) -> Result<Self, String> {
        if edits.is_empty() || edits.len() > MAX_EDIT_BLOCKS {
            return Err("Select between 1 and 250000 blocks".into());
        }
        let mut next = self.clone();
        next.apply_session_edits(edits, target, mode)?;
        Ok(next)
    }
    pub fn transform(&self, operation: PreviewTransform) -> Result<Self, String> {
        let mut next = self.clone();
        next.apply_transform(operation)?;
        Ok(next)
    }
}

pub enum ExportFormat<'a> {
    Litematic { default_author: &'a str },
    SpongeV3,
}

pub fn export(doc: &PreviewSession, format: ExportFormat<'_>) -> Result<Vec<u8>, String> {
    match format {
        ExportFormat::Litematic { default_author } => export_litematic(doc, default_author),
        ExportFormat::SpongeV3 => export_sponge_v3(doc),
    }
}

fn ensure_not_cancelled(cancellation: Option<&AtomicBool>) -> Result<(), String> {
    if cancellation.is_some_and(|value| value.load(Ordering::Relaxed)) {
        return Err("Schematic preview request was cancelled".to_string());
    }
    Ok(())
}

mod edits;

mod decode;
use decode::*;
mod sponge;
use sponge::*;
mod materials;
use materials::{count_materials, materials};
mod builder;
use builder::palette_indices;
mod orientation;
mod transform;

mod coordinates;
use coordinates::*;
mod preserve;
use preserve::*;
mod litematic;
use litematic::*;
mod conversion;
use conversion::*;
mod values;
use values::*;
#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/schematic/src/lib.rs"]
mod tests;
