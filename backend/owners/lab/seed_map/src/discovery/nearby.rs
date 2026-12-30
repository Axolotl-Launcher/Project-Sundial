// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Nearest starts in a fixed-radius disk, independent of loaded map tiles.

use super::{Feature, Marker, Rect, Region, TILE_SIZE, contains};
use crate::{
    DataDir, Layers, Renderer, WORLD_LIMIT, World,
    query::{Query, QueryError},
};

/// Search radii in blocks offered by the nearby structure picker.
pub const NEARBY_RADII: [i32; 3] = [1024, 4096, 16384];
/// Maximum number of nearby structure results to keep.
const RESULT_LIMIT: usize = 8;

pub struct NearbySearch {
    kind: Feature,
    origin: [i32; 2],
    radius: i32,
    bounds: Rect,
    regions: Vec<(i64, Region)>,
    scanned: usize,
    hits: Vec<Marker>,
    operation: Option<Query>,
}

impl Renderer {
    /// Advance one region. The plan owns the query so dropping it between
    /// worker calls still records cancellation.
    pub async fn scan_nearby(
        &self,
        root: &DataDir,
        world: World,
        search: &mut NearbySearch,
    ) -> Result<(), QueryError> {
        let Some((region, kind, query)) = search.begin_region() else {
            return Ok(());
        };
        let mut layers = Layers::default();
        layers.set(kind, true);
        let markers = self
            .query_markers(
                root,
                world.with_layers(layers),
                region,
                &[kind],
                &query.scope,
            )
            .await
            .map_err(QueryError::from);
        search.finish_region(markers)
    }
}

impl NearbySearch {
    fn begin_region(&mut self) -> Option<(Region, Feature, &Query)> {
        let region = self.next_region()?;
        let query = self
            .operation
            .get_or_insert_with(|| Query::start("seed_map.nearby"));
        Some((region, self.kind, query))
    }

    fn finish_region(
        &mut self,
        markers: Result<Vec<Marker>, QueryError>,
    ) -> Result<(), QueryError> {
        let result = markers.map(|hits| self.accept(&hits));
        if (result.is_err() || self.next_region().is_none())
            && let Some(operation) = self.operation.take()
        {
            return operation.record_outcome(result, |&error| error);
        }
        result
    }

    /// Bound the amount of work even for a caller outside the map UI.
    pub fn new(kind: Feature, origin: [i32; 2], radius: i32) -> Self {
        let origin = origin.map(|v| v.clamp(-WORLD_LIMIT, WORLD_LIMIT));
        let radius = radius.clamp(1, NEARBY_RADII[2]);
        let bounds = [
            origin.map(|v| (v - radius).max(-WORLD_LIMIT)),
            origin.map(|v| (v + radius).min(WORLD_LIMIT)),
        ];
        Self {
            kind,
            origin,
            radius,
            bounds,
            regions: search_regions(kind, origin, radius, bounds),
            scanned: 0,
            hits: Vec::new(),
            operation: None,
        }
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn progress(&self) -> (usize, usize) {
        (self.scanned, self.regions.len())
    }

    /// The next marker-only request. Equal-distance ties must all be checked.
    pub fn next_region(&self) -> Option<Region> {
        let &(minimum, region) = self.regions.get(self.scanned)?;
        if self.hits.len() == RESULT_LIMIT
            && distance_squared(self.origin, self.hits[RESULT_LIMIT - 1].at) < minimum
        {
            return None;
        }
        Some(region)
    }

    /// Supply the result of the current region. A failed request should stop the search.
    pub fn accept(&mut self, markers: &[Marker]) {
        let Some(region) = self.next_region() else {
            return;
        };
        let area = region_bounds(region);
        let within = i64::from(self.radius).pow(2);
        self.hits.extend(markers.iter().copied().filter(|marker| {
            marker.kind == self.kind
                && contains(area, marker.at)
                && contains(self.bounds, marker.at)
                && distance_squared(self.origin, marker.at) <= within
        }));
        self.hits
            .sort_unstable_by_key(|m| (distance_squared(self.origin, m.at), *m));
        self.hits.dedup_by_key(|m| m.at);
        self.hits.truncate(RESULT_LIMIT);
        self.scanned += 1;
    }

    /// Only expose rows that cannot move or be displaced by another region.
    pub fn hits(&self) -> &[Marker] {
        let Some(&(minimum, _)) = self.regions.get(self.scanned) else {
            return &self.hits;
        };
        let confirmed = self
            .hits
            .partition_point(|m| distance_squared(self.origin, m.at) < minimum);
        &self.hits[..confirmed]
    }
}

fn distance_squared(a: [i32; 2], b: [i32; 2]) -> i64 {
    i64::from(a[0] - b[0]).pow(2) + i64::from(a[1] - b[1]).pow(2)
}

fn region_bounds(region: Region) -> Rect {
    let size = region.scale * TILE_SIZE - 1;
    [[region.x, region.z], [region.x + size, region.z + size]]
}

/// Center the first tile on the query so even an origin on a grid line
/// usually finds its first results in a single request.
fn search_regions(
    kind: Feature,
    origin: [i32; 2],
    radius: i32,
    [low, high]: Rect,
) -> Vec<(i64, Region)> {
    let scale = match kind {
        Feature::Mansion | Feature::Stronghold if radius > NEARBY_RADII[0] => 64,
        _ => kind.max_scale().min(16),
    };
    let span = TILE_SIZE * scale;
    let starts = |i: usize| {
        let first = origin[i].div_euclid(scale) * scale - span / 2;
        let index = |v: i32| (v - first).div_euclid(span);
        (index(low[i])..=index(high[i])).map(move |n| first + n * span)
    };
    let mut regions = Vec::new();
    let coordinates = starts(0).flat_map(|x| starts(1).map(move |z| (x, z)));
    for (x, z) in coordinates {
        let region = Region {
            x,
            z,
            scale,
            preview: false,
        };
        let [min, max] = region_bounds(region);
        let nearest = std::array::from_fn(|i| origin[i].clamp(min[i], max[i]));
        let minimum = distance_squared(origin, nearest);
        if minimum <= i64::from(radius).pow(2) {
            regions.push((minimum, region));
        }
    }
    regions.sort_unstable_by_key(|(minimum, r)| (*minimum, r.x, r.z));
    regions
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/seed_map/src/discovery/nearby.rs"]
mod tests;
