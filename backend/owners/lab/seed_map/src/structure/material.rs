// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Interpret template palettes and apply their replacement rules in piece order.

use super::{Block, BlockShape, Pack, Position};
use std::collections::HashMap;

pub(super) enum Material {
    Ignore,
    Air,
    Solid([u8; 3], BlockShape),
}

pub(super) fn place_block(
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
        Material::Solid(color, shape) => {
            blocks.insert(
                at,
                Block {
                    at,
                    color: *color,
                    part,
                    shape: *shape,
                },
            );
        }
        _ => (),
    }
}

pub(super) fn color(name: &str, pack: &Pack) -> Material {
    let name = name.trim_start_matches("minecraft:");
    match name {
        "air" | "void_air" | "cave_air" => return Material::Air,
        "structure_void" | "structure_block" | "jigsaw" => return Material::Ignore,
        "chest" | "barrel" | "trapped_chest" => {
            return Material::Solid([255, 181, 37], BlockShape::Cube);
        }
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
    Material::Solid(
        texture.map_or([135, 141, 154], |rgb| {
            rgb.map(|c| (c.powf(1. / 2.2) * 255.) as u8)
        }),
        BlockShape::Cube,
    )
}
