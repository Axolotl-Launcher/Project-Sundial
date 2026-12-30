//! The desktop data scope for seed map queries.

use super::data::DataRoot;
use discovery::Rect;
use ores::{OreChunk, OreKind};
use profile::VersionProfile;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use structure::{Container, Insight, loot::Loot};
use underground::Volume;

pub use axlauncher_seed_map::{
    Block, Dimension, Feature, InvalidSlice, LANES, Layers, Layout, Marker, Part, QueryError,
    Region, TILE_SIZE, Tile, WORLD_LIMIT, World, data_packs::DataPacks, discovery, ores, profile,
    structure, underground, versions, world_import,
};

/// Recompile at the selected version before replacing the active map.
// no-trace: both paths use the seed map owner's single data pack query.
pub async fn add_data_pack(
    root: &DataRoot,
    packs: Option<&DataPacks>,
    path: PathBuf,
    version: &str,
    large: bool,
) -> Result<Arc<DataPacks>, String> {
    if let Some(current) = packs.filter(|p| p.matches(version, large)) {
        current.add(&root.0, path).await
    } else {
        axlauncher_seed_map::data_packs::load(&root.0, &[path], version, large).await
    }
}

// no-trace: the imported world owns the query across file selection and worker calls.
pub async fn world_data_packs(
    root: &DataRoot,
    folder: &Path,
    world: &world_import::ImportedWorld,
) -> Result<Option<Arc<DataPacks>>, String> {
    world.data_packs(&root.0, folder).await
}

/// An active worker lane that accepts the desktop session's data root.
pub struct Renderer(axlauncher_seed_map::Renderer);

impl Renderer {
    pub fn acquire(lane: usize) -> Result<Self, InvalidSlice> {
        axlauncher_seed_map::Renderer::acquire(lane).map(Self)
    }

    // no-trace: passes the shared snapshot to the renderer without starting a query.
    pub fn with_data_packs(self, packs: Option<Arc<DataPacks>>) -> Self {
        Self(self.0.with_data_packs(packs))
    }

    pub async fn render(
        &self,
        root: &DataRoot,
        world: World,
        region: Region,
    ) -> Result<Tile, InvalidSlice> {
        self.0.render(&root.0, world, region).await
    }

    pub async fn markers(
        &self,
        root: &DataRoot,
        world: World,
        region: Region,
    ) -> Result<Vec<Marker>, InvalidSlice> {
        self.0.markers(&root.0, world, region).await
    }

    pub async fn spawn(
        &self,
        root: &DataRoot,
        world: World,
    ) -> Result<Option<[i32; 2]>, InvalidSlice> {
        self.0.spawn(&root.0, world).await
    }

    pub async fn profile(
        &self,
        root: &DataRoot,
        version: &str,
    ) -> Result<VersionProfile, InvalidSlice> {
        self.0.profile(&root.0, version).await
    }

    pub async fn structure(
        &self,
        root: &DataRoot,
        world: World,
        marker: Marker,
    ) -> Result<Layout, QueryError> {
        self.0.structure(&root.0, world, marker).await
    }

    pub async fn footprints(
        &self,
        root: &DataRoot,
        world: World,
        marker: Marker,
    ) -> Result<Vec<Part>, QueryError> {
        self.0.footprints(&root.0, world, marker).await
    }

    pub async fn insight(
        &self,
        root: &DataRoot,
        world: World,
        marker: Marker,
    ) -> Result<Insight, QueryError> {
        self.0.insight(&root.0, world, marker).await
    }

    pub async fn loot(
        &self,
        root: &DataRoot,
        world: World,
        marker: Marker,
        container: &Container,
    ) -> Result<Loot, QueryError> {
        self.0.loot(&root.0, world, marker, container).await
    }

    pub async fn loot_many(
        &self,
        root: &DataRoot,
        world: World,
        marker: Marker,
        containers: &[Container],
    ) -> Vec<Result<Loot, QueryError>> {
        self.0.loot_many(&root.0, world, marker, containers).await
    }

    pub async fn scan_nearby(
        &self,
        root: &DataRoot,
        world: World,
        query: &mut discovery::NearbySearch,
    ) -> Result<(), QueryError> {
        self.0.scan_nearby(&root.0, world, query).await
    }

    pub async fn structures_in(
        &self,
        root: &DataRoot,
        world: World,
        region: Region,
        rect: Rect,
        kinds: &[Feature],
    ) -> Result<Vec<Marker>, QueryError> {
        self.0
            .structures_in(&root.0, world, region, rect, kinds)
            .await
    }

    pub async fn ores(
        &self,
        root: &DataRoot,
        world: World,
        chunk: [i32; 2],
        kinds: &[OreKind],
    ) -> Result<OreChunk, InvalidSlice> {
        self.0.ores(&root.0, world, chunk, kinds).await
    }

    pub async fn underground_chunk(
        &self,
        root: &DataRoot,
        world: World,
        at: [i32; 2],
    ) -> Result<Volume, InvalidSlice> {
        self.0.underground_chunk(&root.0, world, at).await
    }
}
