// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Apply the worker's rotated origins in placement order. Collision boxes can
//! include reserved space, so keep them independent of the visible blocks.

use super::{
    Block, BlockShape, ContainerKind, Layout, Native, Part, Piece, Position, add, piece_bounds,
    rotate,
};
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};
use xz2::read::XzDecoder;

#[derive(Deserialize)]
struct Pack {
    colors: Vec<[u8; 3]>,
    #[serde(default)]
    shapes: HashMap<u16, BlockShape>,
    templates: HashMap<String, Vec<Snapshot>>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(serde::Serialize, PartialEq, Debug))]
struct Snapshot {
    since: i32,
    size: Position,
    runs: Vec<(u32, u16)>,
}

fn pack() -> Result<&'static Pack, String> {
    static PACK: OnceLock<Result<Pack, String>> = OnceLock::new();
    PACK.get_or_init(|| {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut XzDecoder::new(super::assets::JIGSAW), &mut bytes)
            .map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    })
    .as_ref()
    .map_err(Clone::clone)
}

pub(super) fn bounds(native: &Native) -> Result<Vec<Part>, String> {
    native
        .pieces
        .iter()
        .enumerate()
        .map(|(id, piece)| {
            if piece.id != id {
                return Err("Invalid jigsaw piece index".to_owned());
            }
            piece_bounds(piece).ok_or_else(|| format!("Missing bounds for {}", piece.name))
        })
        .collect()
}

pub(super) fn assemble(native: Native, version: i32) -> Result<Layout, String> {
    let parts = bounds(&native)?;
    let mut scene = Scene::default();
    let pack = pack()?;
    // As in the worker, the bare 1.16 label denotes 1.16.5, not 1.16.1.
    let version = if version == 11600 { 11605 } else { version };
    for piece in &native.pieces {
        if piece.name.starts_with("feature/") || super::guide(&piece.name) {
            continue;
        }
        place(&mut scene, pack, piece, &piece.name, version)?;
        if piece.name == "pillager_outpost/watchtower" {
            place(
                &mut scene,
                pack,
                piece,
                "pillager_outpost/watchtower_overgrown",
                version,
            )?;
        } else if piece.name == "ancient_city/structures/camp_1" {
            place(
                &mut scene,
                pack,
                piece,
                "ancient_city/structures/camp_2",
                version,
            )?;
            place(
                &mut scene,
                pack,
                piece,
                "ancient_city/structures/camp_3",
                version,
            )?;
        }
    }
    // Archaeology processors turn only some gravel into brushable blocks.
    for spot in &native.containers {
        let Some(y) = spot
            .y
            .filter(|_| spot.kind == ContainerKind::SuspiciousGravel)
        else {
            continue;
        };
        let at = [spot.x, y, spot.z];
        let color = if spot.rare_archaeology() {
            [187, 130, 236]
        } else {
            [243, 191, 108]
        };
        scene.blocks.insert(
            at,
            Block {
                at,
                color,
                part: spot.piece,
                shape: BlockShape::Cube,
            },
        );
    }
    let mut layout = Layout::new(native, parts, scene.blocks);
    layout.partial |= scene.missing;
    Ok(layout)
}

#[derive(Default)]
struct Scene {
    blocks: HashMap<Position, Block>,
    cells: usize,
    missing: bool,
}

fn transform(piece: &Piece, [x, y, z]: Position) -> Position {
    let mirrored = match piece.mirror {
        1 => [x, y, -z],
        2 => [-x, y, z],
        _ => [x, y, z],
    };
    add(piece.position.xyz(), rotate(mirrored, piece.rotation))
}

fn overgrown(piece: &Piece, [x, y, z]: Position) -> bool {
    let (Some(min), Some(max)) = (piece.min, piece.max) else {
        return false;
    };
    let width = max.x - min.x + 1;
    let depth = max.z - min.z + 1;
    let index = x - min.x + width * (z - min.z + depth * (y - min.y));
    u16::try_from(index).is_ok_and(|i| piece.overgrowth.binary_search(&i).is_ok())
}

impl Pack {
    fn template(&self, name: &str, version: i32) -> Option<&Snapshot> {
        self.templates
            .get(name)?
            .iter()
            .rev()
            .find(|model| model.since <= version)
    }
}

fn place(
    scene: &mut Scene,
    pack: &Pack,
    piece: &Piece,
    name: &str,
    version: i32,
) -> Result<(), String> {
    let Some(model) = pack.template(name, version) else {
        scene.missing = true;
        return Ok(());
    };
    let [width, height, depth] = model.size;
    let overlay = name == "pillager_outpost/watchtower_overgrown";
    let volume = width * height * depth;
    scene.cells += volume as usize;
    if scene.cells > super::BLOCK_LIMIT {
        return Err("Structure exceeds block limit".into());
    }
    let mut index = 0;
    for &(count, material) in &model.runs {
        let end = index + count as i32;
        if material == 0 {
            index = end;
            continue;
        }
        let material = pack.material(material, piece)?;
        let positions = (index..end)
            .map(|i| transform(piece, [i % width, i / (width * depth), i / width % depth]));
        for at in positions.filter(|at| !overlay || overgrown(piece, *at)) {
            super::place_block(&mut scene.blocks, &material, true, at, piece.id);
        }
        index = end;
    }
    if index != volume {
        return Err(format!("Invalid jigsaw template size for {name}"));
    }
    Ok(())
}

impl Pack {
    fn material(&self, index: u16, piece: &Piece) -> Result<super::Material, String> {
        if index == 1 {
            return Ok(super::Material::Air);
        }
        let color = self
            .colors
            .get(usize::from(index - 2))
            .ok_or("Invalid jigsaw color")?;
        let shape = self.shapes.get(&index).copied().unwrap_or_default();
        Ok(super::Material::Solid(
            *color,
            shape.oriented(piece.mirror, piece.rotation),
        ))
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/seed_map/src/structure/jigsaw.rs"]
mod tests;
