// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The ore display mode: the original ore table, the scan cache and the visible candidates.

mod art;
mod marks;
mod scan;
mod view;

pub(super) use art::OreArt;
use view::RangeSliders;

use axlauncher_core::desktop::seed_map::{Dimension, ores::OreKind};
use std::collections::{BTreeSet, HashMap};

/// Ores scan only when the map shows at most this many blocks per pixel.
pub(super) const ORE_MAX_SCALE: f64 = 0.25;
const CACHE_LIMIT: usize = 6_000;
const CACHE_TARGET: usize = 5_400;
/// The Y range when no ore is selected.
const FULL_RANGE: [i32; 2] = [-64, 319];

/// A texture in the bundled ore set or a `minecraft:` item atlas id.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Art {
    Bundled(&'static [u8]),
    Item(&'static str),
}

/// One ore of the original table: home dimension, Y span and artwork.
pub(super) struct OreDef {
    pub kind: OreKind,
    pub dimension: Dimension,
    pub y: [i32; 2],
    pub band_rows: u32,
    pub image: Art,
    pub texture: Art,
    pub deepslate: Option<Art>,
}

/// Paths are relative to this file and include their folders.
macro_rules! bundled {
    ($path:literal) => {
        Art::Bundled(include_bytes!($path))
    };
}

const fn overworld(
    kind: OreKind,
    y: [i32; 2],
    band_rows: u32,
    image: Art,
    texture: Art,
    deepslate: Option<Art>,
) -> OreDef {
    OreDef {
        kind,
        dimension: Dimension::Overworld,
        y,
        band_rows,
        image,
        texture,
        deepslate,
    }
}

const fn block(kind: OreKind, dimension: Dimension, id: &'static str) -> OreDef {
    let nether = matches!(dimension, Dimension::Nether);
    OreDef {
        kind,
        dimension,
        y: if nether { [0, 127] } else { FULL_RANGE },
        band_rows: if nether { 128 } else { 384 },
        image: Art::Item(id),
        texture: Art::Item(id),
        deepslate: None,
    }
}

/// The original ore table in its display order.
pub(super) const ORES: [OreDef; 25] = [
    overworld(
        OreKind::Diamond,
        [-144, 16],
        160,
        bundled!("icons/ores/diamond-ore.png"),
        bundled!("icons/ores/flat/diamond_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_diamond_ore.png")),
    ),
    overworld(
        OreKind::Iron,
        [-64, 319],
        384,
        bundled!("icons/ores/iron-ore.png"),
        bundled!("icons/ores/flat/iron_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_iron_ore.png")),
    ),
    overworld(
        OreKind::IronVein,
        [-60, -8],
        128,
        bundled!("icons/ores/block-of-raw-iron.png"),
        bundled!("icons/ores/flat/iron_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_iron_ore.png")),
    ),
    overworld(
        OreKind::Copper,
        [-16, 112],
        144,
        bundled!("icons/ores/copper-ore.png"),
        bundled!("icons/ores/flat/copper_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_copper_ore.png")),
    ),
    overworld(
        OreKind::CopperVein,
        [0, 50],
        128,
        bundled!("icons/ores/block-of-raw-copper.png"),
        bundled!("icons/ores/flat/copper_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_copper_ore.png")),
    ),
    overworld(
        OreKind::Gold,
        [-64, 32],
        104,
        bundled!("icons/ores/gold-ore.png"),
        bundled!("icons/ores/flat/gold_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_gold_ore.png")),
    ),
    overworld(
        OreKind::Redstone,
        [-96, 15],
        112,
        bundled!("icons/ores/redstone-ore.png"),
        bundled!("icons/ores/flat/redstone_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_redstone_ore.png")),
    ),
    overworld(
        OreKind::Lapis,
        [-64, 64],
        136,
        bundled!("icons/ores/lapis-lazuli-ore.png"),
        bundled!("icons/ores/flat/lapis_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_lapis_ore.png")),
    ),
    overworld(
        OreKind::Coal,
        [0, 319],
        328,
        bundled!("icons/ores/coal-ore.png"),
        bundled!("icons/ores/flat/coal_ore.png"),
        Some(bundled!("icons/ores/flat/deepslate_coal_ore.png")),
    ),
    OreDef {
        kind: OreKind::Netherite,
        dimension: Dimension::Nether,
        y: [8, 119],
        band_rows: 128,
        image: bundled!("icons/ores/ancient-debris.png"),
        texture: bundled!("icons/ores/flat/ancient_debris_side.png"),
        deepslate: None,
    },
    block(
        OreKind::Emerald,
        Dimension::Overworld,
        "minecraft:emerald_ore",
    ),
    block(
        OreKind::Quartz,
        Dimension::Nether,
        "minecraft:nether_quartz_ore",
    ),
    block(
        OreKind::NetherGold,
        Dimension::Nether,
        "minecraft:nether_gold_ore",
    ),
    block(
        OreKind::Andesite,
        Dimension::Overworld,
        "minecraft:andesite",
    ),
    block(OreKind::Diorite, Dimension::Overworld, "minecraft:diorite"),
    block(OreKind::Granite, Dimension::Overworld, "minecraft:granite"),
    block(OreKind::Dirt, Dimension::Overworld, "minecraft:dirt"),
    block(OreKind::Gravel, Dimension::Overworld, "minecraft:gravel"),
    block(
        OreKind::Infested,
        Dimension::Overworld,
        "minecraft:infested_stone",
    ),
    block(
        OreKind::Deepslate,
        Dimension::Overworld,
        "minecraft:deepslate",
    ),
    block(OreKind::Tuff, Dimension::Overworld, "minecraft:tuff"),
    block(OreKind::Clay, Dimension::Overworld, "minecraft:clay"),
    block(
        OreKind::Blackstone,
        Dimension::Nether,
        "minecraft:blackstone",
    ),
    block(OreKind::Magma, Dimension::Nether, "minecraft:magma_block"),
    block(OreKind::SoulSand, Dimension::Nether, "minecraft:soul_sand"),
];

pub(super) fn definition(kind: OreKind) -> &'static OreDef {
    ORES.iter().find(|ore| ore.kind == kind).unwrap_or(&ORES[0])
}

pub(super) fn label_key(kind: OreKind) -> &'static str {
    match kind {
        OreKind::Diamond => "seed-map.ore.diamond",
        OreKind::Iron => "seed-map.ore.iron",
        OreKind::IronVein => "seed-map.ore.iron-vein",
        OreKind::Copper => "seed-map.ore.copper",
        OreKind::CopperVein => "seed-map.ore.copper-vein",
        OreKind::Gold => "seed-map.ore.gold",
        OreKind::Redstone => "seed-map.ore.redstone",
        OreKind::Lapis => "seed-map.ore.lapis",
        OreKind::Coal => "seed-map.ore.coal",
        OreKind::Netherite => "seed-map.ore.netherite",
        OreKind::Emerald => "seed-map.ore.emerald",
        OreKind::Quartz => "seed-map.ore.quartz",
        OreKind::NetherGold => "seed-map.ore.nether_gold",
        OreKind::Andesite => "seed-map.ore.andesite",
        OreKind::Diorite => "seed-map.ore.diorite",
        OreKind::Granite => "seed-map.ore.granite",
        OreKind::Dirt => "seed-map.ore.dirt",
        OreKind::Gravel => "seed-map.ore.gravel",
        OreKind::Infested => "seed-map.ore.infested",
        OreKind::Deepslate => "seed-map.ore.deepslate",
        OreKind::Tuff => "seed-map.ore.tuff",
        OreKind::Clay => "seed-map.ore.clay",
        OreKind::Blackstone => "seed-map.ore.blackstone",
        OreKind::Magma => "seed-map.ore.magma",
        OreKind::SoulSand => "seed-map.ore.soul_sand",
    }
}

/// Wide bands are expensive, so the per-pass chunk budget shrinks with the tallest band.
pub(super) fn scan_budget(kinds: &BTreeSet<OreKind>) -> usize {
    let rows = kinds
        .iter()
        .map(|&kind| definition(kind).band_rows)
        .max()
        .unwrap_or(1)
        .max(1);
    (33_600. / f64::from(rows)).round().max(60.) as usize
}

pub(super) fn y_range(kinds: &BTreeSet<OreKind>) -> [i32; 2] {
    let spans = kinds.iter().map(|&kind| definition(kind).y);
    spans
        .reduce(|[a, b], [c, d]| [a.min(c), b.max(d)])
        .unwrap_or(FULL_RANGE)
}

/// A candidate ore block, kept once per kind and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Hit {
    pub kind: OreKind,
    pub at: [i32; 3],
}

impl Hit {
    pub fn key(self) -> [i32; 4] {
        let [x, y, z] = self.at;
        [i32::from(self.kind.index()), x, y, z]
    }
}

/// What a scan context depends on; a change discards the chunk cache.
#[derive(Clone, PartialEq, Eq)]
struct ScanKey {
    world: axlauncher_core::desktop::seed_map::World,
    kinds: BTreeSet<OreKind>,
}

/// Ore selection, Y filter, chunk cache and scan progress.
#[derive(Default)]
pub(super) struct OreLayer {
    pub selected: BTreeSet<OreKind>,
    pub y_min: Option<i32>,
    pub y_max: Option<i32>,
    cache: HashMap<[i32; 2], Vec<Hit>>,
    key: Option<ScanKey>,
    generation: u64,
    pub scanning: bool,
    pub truncated: bool,
    pub processed: usize,
    pub total: usize,
    pub failed: bool,
    pub hits: Vec<Hit>,
    pub sliders: Option<RangeSliders>,
}

impl OreLayer {
    pub fn with_default() -> Self {
        Self {
            selected: BTreeSet::from([OreKind::Diamond]),
            ..Self::default()
        }
    }

    /// The selection limited to ores that generate in `dimension`.
    pub fn active(&self, available: &[OreKind]) -> BTreeSet<OreKind> {
        self.selected
            .iter()
            .copied()
            .filter(|kind| available.contains(kind))
            .collect()
    }

    pub fn y_bounds(&self, available: &[OreKind]) -> [i32; 2] {
        let [low, high] = y_range(&self.active(available));
        let min = self.y_min.unwrap_or(low).clamp(low, high);
        let max = self.y_max.unwrap_or(high).clamp(min, high);
        [min, max]
    }

    pub fn reset_range(&mut self) {
        self.y_min = None;
        self.y_max = None;
    }

    pub fn stop(&mut self) {
        self.generation += 1;
        self.scanning = false;
    }

    fn prune(&mut self, center: [i32; 2]) {
        if self.cache.len() <= CACHE_LIMIT {
            return;
        }
        let distance = |[cx, cz]: [i32; 2]| {
            let (dx, dz) = (i64::from(cx - center[0]), i64::from(cz - center[1]));
            dx * dx + dz * dz
        };
        let mut chunks = self.cache.keys().copied().collect::<Vec<_>>();
        chunks.sort_by_key(|&chunk| std::cmp::Reverse(distance(chunk)));
        let excess = self.cache.len() - CACHE_TARGET;
        for chunk in chunks.into_iter().take(excess) {
            self.cache.remove(&chunk);
        }
    }
}
