// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cubiomes piece bounds and versioned structure template placement.

use super::{DataDir, Feature, Marker, Renderer, World, assets};
use flate2::read::GzDecoder;
use native::{Native, Pack, Piece, Position, Template};
use std::{collections::HashMap, io::Read};

mod insight;
mod jigsaw;
pub mod loot;
pub(super) mod native;

pub use insight::{Insight, PieceInfo};
pub use native::{
    Capabilities, Container, ContainerKind, FixedItem, Landmark, LandmarkKind, Variant,
};

const BLOCK_LIMIT: usize = 2_000_000;

#[derive(Debug)]
pub struct Layout {
    pub parts: Vec<Part>,
    /// Final occupied cells ordered by layer, row and column (Y, Z, X).
    pub blocks: Vec<Block>,
    pub chests: Vec<[i32; 2]>,
    pub partial: bool,
    pub relative_height: bool,
    pub insight: Insight,
}

#[derive(Debug)]
pub struct Part {
    pub name: String,
    pub min: Position,
    pub max: Position,
    pub portal: bool,
    pub eyes: Option<u8>,
}

#[derive(Debug, Clone, Copy)]
pub struct Block {
    pub at: Position,
    pub color: [u8; 3],
    pub part: usize,
}

impl Renderer {
    pub async fn structure(
        &self,
        root: &DataDir,
        world: World,
        marker: Marker,
    ) -> Result<Layout, String> {
        let native = self.native(root, world, marker).await?;
        if marker.kind.has_jigsaw_layout() {
            return jigsaw::assemble(native, world.version);
        }
        let pack = load_pack(marker.kind, world.version)?;
        assemble(native, marker, pack)
    }

    /// Map overlays only need the jigsaw boxes, even for multi-storey structures.
    pub async fn footprints(
        &self,
        root: &DataDir,
        world: World,
        marker: Marker,
    ) -> Result<Vec<Part>, String> {
        if marker.kind.has_jigsaw_layout() {
            return jigsaw::bounds(&self.native(root, world, marker).await?);
        }
        Ok(self.structure(root, world, marker).await?.parts)
    }

    /// Structure facts without placing template blocks, for scans over many structures.
    pub async fn insight(
        &self,
        root: &DataDir,
        world: World,
        marker: Marker,
    ) -> Result<Insight, String> {
        let native = self.native(root, world, marker).await?;
        Ok(Insight::from(native))
    }

    async fn native(&self, root: &DataDir, world: World, marker: Marker) -> Result<Native, String> {
        let query = details_query(world, marker);
        let json = self.0.details(root, query).await?;
        serde_json::from_value(json).map_err(|e| e.to_string())
    }
}

/// The worker's structure details request for one marker.
fn details_query(world: World, marker: Marker) -> serde_json::Value {
    let [x, z] = marker.at;
    serde_json::json!({
        "details": true,
        "seed": (world.seed as u64).to_string(),
        "version": world.version,
        "dimension": world.dimension as i32,
        "flags": world.flags(),
        "feature": marker.kind as u32,
        "x": x,
        "z": z,
    })
}

fn load_pack(kind: Feature, version: i32) -> Result<Pack, String> {
    if !matches!(
        kind,
        Feature::EndCity
            | Feature::Shipwreck
            | Feature::Outpost
            | Feature::Igloo
            | Feature::RuinedPortal
            | Feature::NetherFossil
    ) {
        return Ok(Pack::default());
    }
    let Some(bytes) = assets::templates(version) else {
        return Ok(Pack::default());
    };
    let mut data = Vec::new();
    GzDecoder::new(bytes)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&data).map_err(|e| e.to_string())
}

fn rotate([x, y, z]: Position, angle: i32) -> Position {
    match angle.rem_euclid(360) {
        90 => [-z, y, x],
        180 => [-x, y, -z],
        270 => [z, y, -x],
        _ => [x, y, z],
    }
}
fn add([x, y, z]: Position, [dx, dy, dz]: Position) -> Position {
    [x + dx, y + dy, z + dz]
}
fn pivot(at: Position, center: Position, angle: i32) -> Position {
    add(add(at, center), rotate(center, angle).map(|v| -v))
}

struct Placement {
    name: String,
    at: Position,
    angle: i32,
    mirror: bool,
}

fn placements(native: &Native, marker: Marker, pack: &Pack) -> Vec<Placement> {
    let v = &native.variant.unwrap_or_default();
    let [x, z] = marker.at.map(|v| v.div_euclid(16) * 16);
    let angle = v.rotation;
    match marker.kind {
        Feature::NetherFossil => vec![Placement {
            name: format!("nether_fossils/fossil_{}", v.start + 1),
            at: add([x, 0, z], v.offset.xyz()),
            angle,
            mirror: false,
        }],
        Feature::RuinedPortal => {
            let name = format!(
                "ruined_portal/{}portal_{}",
                if v.giant { "giant_" } else { "" },
                v.start
            );
            let Some(t) = pack.templates.get(&name) else {
                return vec![];
            };
            let at = pivot([x, 0, z], [t.size[0] / 2, 0, t.size[2] / 2], angle);
            vec![Placement {
                name,
                at,
                angle,
                mirror: v.mirror != 0,
            }]
        }
        Feature::Igloo => igloo(native),
        _ => native
            .pieces
            .iter()
            .filter(|p| p.position_known != Some(false))
            .map(|p| placement(p, marker.kind, angle))
            .collect(),
    }
}

fn placement(piece: &Piece, kind: Feature, rotation: i32) -> Placement {
    let name = piece.name.trim_start_matches("minecraft:");
    let name = if kind == Feature::EndCity {
        format!("end_city/{}", name.trim_start_matches("end_city/"))
    } else {
        name.to_owned()
    };
    Placement {
        name,
        at: piece.position.xyz(),
        angle: if kind == Feature::Outpost {
            rotation
        } else {
            piece.rotation
        },
        mirror: false,
    }
}

fn igloo(native: &Native) -> Vec<Placement> {
    let Some(top) = native.pieces.iter().find(|p| p.name == "igloo/top") else {
        return vec![];
    };
    let variant = &native.variant.unwrap_or_default();
    let angle = variant.rotation + 180 * variant.mirror;
    let place = |name: &str, offset, center| Placement {
        name: format!("igloo/{name}"),
        at: pivot(add(top.position.xyz(), offset), center, angle),
        angle,
        mirror: false,
    };
    let mut result = vec![];
    let depth = variant.size;
    if variant.basement && (4..=11).contains(&depth) {
        result.push(place("bottom", [0, -3 - depth * 3, -2], [3, 0, 7]));
        for i in 0..depth - 1 {
            result.push(place("middle", [2, -3 - i * 3, 4], [1, 0, 1]));
        }
    }
    result.push(place("top", [0; 3], [3, 0, 5]));
    result
}

fn assemble(native: Native, marker: Marker, pack: Pack) -> Result<Layout, String> {
    let mut parts = Vec::new();
    let mut blocks = HashMap::new();
    let mut remaining = BLOCK_LIMIT;
    for placement in placements(&native, marker, &pack) {
        let Some(template) = pack.templates.get(&placement.name) else {
            continue;
        };
        remaining = remaining
            .checked_sub(template.blocks.len())
            .ok_or("Structure exceeds block limit")?;
        let part = placement.place(template, &pack, parts.len(), &mut blocks)?;
        parts.push(part);
    }
    if parts.is_empty() {
        parts = native.pieces.iter().filter_map(piece_bounds).collect();
    }
    Ok(Layout::new(native, parts, blocks))
}

impl Layout {
    /// Preview part and height, keeping the engine's loot ID and world height intact.
    pub fn container_anchor(&self, container: &Container) -> (usize, Option<i32>) {
        // The preview places the basement first, with its chest at local Y 1.
        let basement = |part: &Part| part.name == "igloo/bottom";
        if container.y.is_none()
            && container.table.as_deref() == Some("chests/igloo_chest")
            && let Some(part) = self.parts.iter().position(basement)
        {
            return (part, Some(self.parts[part].min[1] + 1));
        }
        (container.piece, container.y)
    }

    fn new(native: Native, parts: Vec<Part>, blocks: HashMap<Position, Block>) -> Self {
        let insight = Insight::from(native);
        // Shared edges can tie in the depth buffer. Resolve them in the same
        // order on every load, with adjacent X cells contiguous for rendering.
        let mut blocks: Vec<_> = blocks.into_values().collect();
        blocks.sort_unstable_by_key(|block| {
            let [x, y, z] = block.at;
            [y, z, x]
        });
        Self {
            parts,
            blocks,
            chests: insight.containers().map(|c| [c.x, c.z]).collect(),
            partial: insight.truncated
                || insight.has_limit("partial_layout")
                || insight.has_limit("jigsaw_pool_or_template_unsupported"),
            relative_height: insight.has_limit("relative_height")
                || insight.has_limit("height_placeholder"),
            insight,
        }
    }
}

fn piece_bounds(piece: &Piece) -> Option<Part> {
    if piece.position_known == Some(false) {
        return None;
    }
    Some(Part {
        name: piece.name.clone(),
        min: piece.min?.xyz(),
        max: piece.max?.xyz(),
        portal: piece.end_portal_room,
        eyes: piece.portal_eyes,
    })
}

impl Placement {
    fn transform(&self, [x, y, z]: Position) -> Position {
        add(
            self.at,
            rotate([if self.mirror { -x } else { x }, y, z], self.angle),
        )
    }
    fn place(
        self,
        template: &Template,
        pack: &Pack,
        part: usize,
        blocks: &mut HashMap<Position, Block>,
    ) -> Result<Part, String> {
        let palette: Vec<_> = template
            .palette
            .iter()
            .map(|state| color(&state.name, pack))
            .collect();
        for &[x, y, z, index] in &template.blocks {
            let at = self.transform([x, y, z]);
            let material = palette.get(index as usize).ok_or("Invalid palette entry")?;
            place_block(blocks, material, template.overwrite_air, at, part);
        }
        let end = self.transform(template.size.map(|n| n - 1));
        let min = std::array::from_fn(|i| self.at[i].min(end[i]));
        let max = std::array::from_fn(|i| self.at[i].max(end[i]));
        Ok(Part {
            name: self.name,
            min,
            max,
            portal: false,
            eyes: None,
        })
    }
}

enum Material {
    Ignore,
    Air,
    Solid([u8; 3]),
}
fn place_block(
    blocks: &mut HashMap<Position, Block>,
    material: &Material,
    overwrite: bool,
    at: Position,
    part: usize,
) {
    match material {
        Material::Air if overwrite => {
            blocks.remove(&at);
        }
        Material::Solid(color) => {
            blocks.insert(
                at,
                Block {
                    at,
                    color: *color,
                    part,
                },
            );
        }
        _ => (),
    }
}
fn color(name: &str, pack: &Pack) -> Material {
    let name = name.trim_start_matches("minecraft:");
    match name {
        "air" | "void_air" | "cave_air" => return Material::Air,
        "structure_void" | "structure_block" | "jigsaw" => return Material::Ignore,
        "chest" | "barrel" | "trapped_chest" => return Material::Solid([255, 181, 37]),
        _ => (),
    }
    let base = name
        .trim_end_matches("_stairs")
        .trim_end_matches("_slab")
        .trim_end_matches("_fence");
    let candidates = [
        name.to_owned(),
        format!("{name}_side"),
        format!("{base}_planks"),
        format!("{base}_block"),
        format!("{base}s"),
        base.to_owned(),
    ];
    let texture = candidates
        .iter()
        .find_map(|key| pack.colors.get(&format!("minecraft:block/{key}")));
    Material::Solid(texture.map_or([135, 141, 154], |rgb| {
        rgb.map(|c| (c.powf(1. / 2.2) * 255.) as u8)
    }))
}
