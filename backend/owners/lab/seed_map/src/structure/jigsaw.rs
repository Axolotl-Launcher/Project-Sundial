// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Apply the worker's rotated origins in placement order. Collision boxes can
//! include reserved space, so keep them independent of the visible blocks.

use super::{Block, Layout, Native, Part, Piece, Position, add, piece_bounds, rotate};
use flate2::read::GzDecoder;
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Deserialize)]
struct Pack {
    colors: Vec<[u8; 3]>,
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
        std::io::Read::read_to_end(&mut GzDecoder::new(super::assets::JIGSAW), &mut bytes)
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
        if piece.name.starts_with("feature/") {
            continue;
        }
        place(&mut scene, pack, piece, &piece.name, version)?;
        if piece.name == "ancient_city/structures/camp_1" {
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

fn place(
    scene: &mut Scene,
    pack: &Pack,
    piece: &Piece,
    name: &str,
    version: i32,
) -> Result<(), String> {
    let Some(model) = pack
        .templates
        .get(name)
        .and_then(|versions| versions.iter().rev().find(|model| model.since <= version))
    else {
        scene.missing = true;
        return Ok(());
    };
    let [width, height, depth] = model.size;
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
        let material = match material {
            1 => super::Material::Air,
            n => super::Material::Solid(
                *pack
                    .colors
                    .get(usize::from(n - 2))
                    .ok_or("Invalid jigsaw color")?,
            ),
        };
        for i in index..end {
            let offset = [i % width, i / (width * depth), i / width % depth];
            let at = add(piece.position.xyz(), rotate(offset, piece.rotation));
            super::place_block(&mut scene.blocks, &material, true, at, piece.id);
        }
        index = end;
    }
    if index != volume {
        return Err(format!("Invalid jigsaw template size for {name}"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/seed_map/src/structure/jigsaw.rs"]
mod tests;
