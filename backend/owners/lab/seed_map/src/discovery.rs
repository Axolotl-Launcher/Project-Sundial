// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    DataDir, Feature, Layers, Marker, Region, Renderer, TILE_SIZE, World,
    query::{Query, QueryError},
};

mod nearby;
pub use nearby::{NEARBY_RADII, NearbySearch};

const DISCOVERY_SCALE: i32 = 4;

pub type Rect = [[i32; 2]; 2];

pub fn discovery_regions([min, max]: Rect) -> Vec<Region> {
    let span = DISCOVERY_SCALE * TILE_SIZE;
    let cells =
        |low: i32, high: i32| (low.div_euclid(span)..=high.div_euclid(span)).map(move |c| c * span);
    cells(min[0], max[0])
        .flat_map(|x| {
            cells(min[1], max[1]).map(move |z| Region {
                x,
                z,
                scale: DISCOVERY_SCALE,
                preview: false,
            })
        })
        .collect()
}

pub fn contains([min, max]: Rect, [x, z]: [i32; 2]) -> bool {
    (min[0]..=max[0]).contains(&x) && (min[1]..=max[1]).contains(&z)
}

impl Renderer {
    pub async fn structures_in(
        &self,
        root: &DataDir,
        world: World,
        region: Region,
        rect: Rect,
        kinds: &[Feature],
    ) -> Result<Vec<Marker>, QueryError> {
        let mut layers = Layers::default();
        for &kind in kinds {
            layers.set(kind, true);
        }
        let world = world.with_layers(layers);
        let query = Query::start("seed_map.structures_in");
        let markers = self
            .query_markers(root, world, region, kinds, &query.scope)
            .await;
        let mut markers = query.record_outcome(markers, |error| error.into())?;
        markers.retain(|marker| kinds.contains(&marker.kind) && contains(rect, marker.at));
        Ok(markers)
    }
}
