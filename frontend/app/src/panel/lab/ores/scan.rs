// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Center-first ore scans of the viewport in cancellable batches, as the original ore layer.

use super::{Hit, ORE_MAX_SCALE, ORES, OreLayer, ScanKey, scan_budget};
use crate::panel::lab::{Lab, mode::Mode};
use axlauncher_core::desktop::data::DataRoot;
use axlauncher_core::desktop::seed_map::{
    InvalidSlice, LANES, Renderer, World,
    ores::{ORE_MIN_VERSION, OreChunk, OreKind, supports_ores},
};
use axlauncher_ui::{AppContext, AsyncApp, Context, WeakEntity};
use std::{
    collections::{BTreeSet, HashSet},
    time::Duration,
};

const SCAN_BATCH: usize = 8;
/// Panning restarts the scan; it waits this long for the view to settle.
const SCAN_DELAY: Duration = Duration::from_millis(180);
/// Ore scans share the last tile lane so tiles keep two lanes to themselves.
const ORE_LANE: usize = LANES - 1;

type Scanned = Result<Vec<([i32; 2], OreChunk)>, InvalidSlice>;

async fn scan_batch(
    root: DataRoot,
    world: World,
    kinds: Vec<OreKind>,
    batch: Vec<[i32; 2]>,
) -> Scanned {
    let renderer = Renderer::acquire(ORE_LANE)?;
    let mut cells = Vec::with_capacity(batch.len());
    for chunk in batch {
        cells.push((chunk, renderer.ores(&root, world, chunk, &kinds).await?));
    }
    Ok(cells)
}

/// One pass over the uncached chunks of the view.
struct Scan {
    root: DataRoot,
    world: World,
    kinds: Vec<OreKind>,
    missing: Vec<[i32; 2]>,
    generation: u64,
}

async fn run_scan(scan: Scan, view: WeakEntity<Lab>, cx: &mut AsyncApp) {
    cx.background_executor().timer(SCAN_DELAY).await;
    for batch in scan.missing.chunks(SCAN_BATCH) {
        let job = scan_batch(
            scan.root.clone(),
            scan.world,
            scan.kinds.clone(),
            batch.to_vec(),
        );
        let scanned = cx.background_spawn(job).await;
        let generation = scan.generation;
        let keep = view.update(cx, |lab, cx| lab.ores_scanned(generation, scanned, cx));
        if !keep.unwrap_or(false) {
            break;
        }
    }
}

/// Chunks touching the view, optionally sorted nearest the center first.
fn viewport_chunks(lab: &Lab, sorted: bool) -> Vec<[i32; 2]> {
    let camera = lab.camera;
    let [left, top] = camera.world(camera.bounds.origin);
    let [right, bottom] = camera.world(camera.bounds.bottom_right());
    let chunk = |v: f64| (v.floor() as i32).div_euclid(16);
    let (xs, zs) = (chunk(left)..=chunk(right), chunk(top)..=chunk(bottom));
    let mut chunks = xs
        .flat_map(|x| zs.clone().map(move |z| [x, z]))
        .collect::<Vec<_>>();
    if sorted {
        let [cx, cz] = camera.center.map(|v| v / 16.);
        let distance = |[x, z]: [i32; 2]| (f64::from(x) - cx).powi(2) + (f64::from(z) - cz).powi(2);
        chunks.sort_by(|a, b| distance(*a).total_cmp(&distance(*b)));
    }
    chunks
}

impl OreLayer {
    fn clear_view(&mut self) {
        self.stop();
        self.hits.clear();
        self.processed = 0;
        self.total = 0;
    }

    fn adopt(&mut self, world: World, kinds: &BTreeSet<OreKind>) {
        let same = self
            .key
            .as_ref()
            .is_some_and(|key| key.world.same_ores(world) && key.kinds == *kinds);
        if same {
            return;
        }
        self.key = Some(ScanKey {
            world,
            kinds: kinds.clone(),
        });
        self.cache.clear();
        self.truncated = false;
        self.failed = false;
    }

    /// Keeps one candidate per ore and column, nearest the view center first.
    fn rebuild(
        &mut self,
        chunks: &[[i32; 2]],
        kinds: &BTreeSet<OreKind>,
        [low, high]: [i32; 2],
        center: [f64; 2],
    ) {
        let mut columns = HashSet::new();
        let mut hits = chunks
            .iter()
            .filter_map(|chunk| self.cache.get(chunk))
            .flatten()
            .filter(|hit| kinds.contains(&hit.kind) && (low..=high).contains(&hit.at[1]))
            .filter(|hit| columns.insert((hit.kind, hit.at[0], hit.at[2])))
            .copied()
            .collect::<Vec<Hit>>();
        let distance = |hit: &Hit| {
            (f64::from(hit.at[0]) - center[0]).powi(2) + (f64::from(hit.at[2]) - center[1]).powi(2)
        };
        hits.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        self.hits = hits;
    }

    fn store(&mut self, cells: Vec<([i32; 2], OreChunk)>) {
        for (chunk, cell) in cells {
            self.truncated |= cell.truncated;
            let hits = cell.hits.into_iter().map(|hit| Hit {
                kind: hit.kind,
                at: hit.at,
            });
            self.cache.insert(chunk, hits.collect());
        }
    }
}

impl Lab {
    /// Ores the selected release generates in the current dimension, in table order.
    pub(in crate::panel::lab) fn available_ores(&self, cx: &axlauncher_ui::App) -> Vec<OreKind> {
        if !self.ores_supported() {
            return Vec::new();
        }
        ORES.iter()
            .filter(|ore| ore.dimension == self.dimension)
            .map(|ore| ore.kind)
            .filter(|&kind| self.ore_supported(kind, cx))
            .collect()
    }

    /// Ore prediction needs Java 1.13; the End has no ores to scan.
    pub(in crate::panel::lab) fn ores_supported(&self) -> bool {
        self.world
            .is_some_and(|world| world.version_code() >= ORE_MIN_VERSION)
    }

    fn scan_target(&self, cx: &axlauncher_ui::App) -> Option<(World, BTreeSet<OreKind>)> {
        let world = self
            .world
            .filter(|_| self.mode == Mode::Ores && self.error.is_none())?;
        let kinds = self.ores.active(&self.available_ores(cx));
        let ready = supports_ores(world) && self.camera.scale <= ORE_MAX_SCALE && !kinds.is_empty();
        ready.then_some((world, kinds))
    }

    /// Rebuilds visible candidates and schedules a scan of uncached chunks.
    pub(in crate::panel::lab) fn refresh_ores(&mut self, cx: &mut Context<'_, Self>) {
        let Some((world, kinds)) = self.scan_target(cx) else {
            self.ores.clear_view();
            return;
        };
        self.ores.adopt(world, &kinds);
        self.rebuild_ores(cx);
        let budget = scan_budget(&kinds);
        let missing = viewport_chunks(self, true)
            .into_iter()
            .filter(|chunk| !self.ores.cache.contains_key(chunk))
            .take(budget)
            .collect::<Vec<_>>();
        self.ores.stop();
        self.ores.processed = 0;
        self.ores.total = missing.len();
        if missing.is_empty() {
            return;
        }
        self.ores.scanning = true;
        self.start_scan(world, kinds.into_iter().collect(), missing, cx);
    }

    /// Reapplies the kind and Y filters without scanning.
    pub(in crate::panel::lab) fn rebuild_ores(&mut self, cx: &axlauncher_ui::App) {
        let available = self.available_ores(cx);
        let kinds = self.ores.active(&available);
        let bounds = self.ores.y_bounds(&available);
        let chunks = viewport_chunks(self, false);
        let center = self.camera.center;
        self.ores.rebuild(&chunks, &kinds, bounds, center);
    }

    fn start_scan(
        &mut self,
        world: World,
        kinds: Vec<OreKind>,
        missing: Vec<[i32; 2]>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let generation = self.ores.generation;
        let scan = Scan {
            root,
            world,
            kinds,
            missing,
            generation,
        };
        cx.spawn(async move |view, cx| run_scan(scan, view, cx).await)
            .detach();
    }

    fn ores_scanned(
        &mut self,
        generation: u64,
        scanned: Scanned,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if generation != self.ores.generation {
            return false;
        }
        cx.notify();
        let cells = match scanned {
            Ok(cells) => cells,
            Err(error) => {
                tracing::warn!(?error, "Ore scan failed");
                self.ores.failed = true;
                self.ores.scanning = false;
                return false;
            }
        };
        self.ores.processed += cells.len();
        self.ores.store(cells);
        let center = self.camera.center.map(|v| (v / 16.).floor() as i32);
        self.ores.prune(center);
        self.rebuild_ores(cx);
        self.ores.scanning = self.ores.processed < self.ores.total;
        self.ores.scanning
    }
}
