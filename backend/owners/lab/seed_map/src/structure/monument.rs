// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cutaway of the procedurally generated monument. The worker owns the maze,
//! room grouping, design choices and decoration.

use super::{Block, Layout, Native, Part, Piece, Position, jigsaw};
use serde::Deserialize;
use std::collections::HashMap;

mod rooms;
mod shell;

#[derive(Deserialize)]
pub(super) struct Model {
    openings: Vec<u8>,
    rooms: Vec<Room>,
}

#[derive(Deserialize)]
struct Room {
    cell: i8,
    design: u8,
    pillar: u8,
    #[serde(default)]
    sponges: [u64; 2],
}

type Color = [u8; 3];
const BRICK: Color = [93, 179, 163];
const STONE: Color = [83, 143, 143];
const DARK: Color = [34, 84, 81];
const LIGHT: Color = [213, 253, 240];
const GOLD: Color = [253, 195, 40];
const SPONGE: Color = [211, 190, 65];

/// Monument pieces use oriented boxes, with their local origin on a different
/// corner for each facing. East and west exchange the local horizontal axes.
struct Brush<'a> {
    blocks: &'a mut HashMap<Position, Block>,
    piece: &'a Piece,
    bounds: &'a Part,
}

fn cuboid([x0, y0, z0]: Position, [x1, y1, z1]: Position) -> impl Iterator<Item = Position> {
    (y0..=y1).flat_map(move |y| (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| [x, y, z])))
}

impl Brush<'_> {
    fn world(&self, [x, y, z]: Position) -> Position {
        let offset = match self.piece.rotation {
            0 => [x, y, -z],
            90 => [z, y, x],
            270 => [-z, y, x],
            _ => [x, y, z],
        };
        super::add(self.piece.position.xyz(), offset)
    }

    fn block(&self, point: Position, color: Color) -> Block {
        let at = self.world(point);
        // Ceilings, the penthouse floor and the rear wing supports can
        // cross the generating room's box. They belong to the outer shell
        // for picking and isolation. Keep the generator's room bounds intact.
        let inside = (0..3).all(|i| (self.bounds.min[i]..=self.bounds.max[i]).contains(&at[i]));
        Block {
            at,
            color,
            part: if inside { self.piece.id } else { 0 },
            shape: super::BlockShape::Cube,
        }
    }

    fn put(&mut self, point: Position, color: Color) {
        let block = self.block(point, color);
        self.blocks.insert(block.at, block);
    }

    fn fill(&mut self, from: Position, to: Position, color: Color) {
        for point in cuboid(from, to) {
            self.put(point, color);
        }
    }

    fn clear(&mut self, from: Position, to: Position) {
        for point in cuboid(from, to) {
            self.blocks.remove(&self.world(point));
        }
    }

    /// Ceiling patches fill open water without replacing the exterior steps.
    fn ceiling(&mut self, from: Position, to: Position) {
        for point in cuboid(from, to) {
            let block = self.block(point, STONE);
            self.blocks.entry(block.at).or_insert(block);
        }
    }

    fn rim(&mut self, [x0, z0, x1, z1]: [i32; 4], y: i32, color: Color) {
        for x in [x0, x1] {
            self.fill([x, y, z0], [x, y, z1], color);
        }
        for z in [z0, z1] {
            self.fill([x0, y, z], [x1, y, z], color);
        }
    }
}

pub(super) fn assemble(native: Native) -> Result<Layout, String> {
    let parts = jigsaw::bounds(&native)?;
    if parts.is_empty() && !native.supported {
        return Ok(Layout::new(native, parts, HashMap::new()));
    }
    let model = native.monument.as_ref().ok_or("Missing monument layout")?;
    if model.openings.len() != 75 || model.rooms.len() != parts.len() || parts.len() > 43 {
        return Err("Invalid monument room graph".into());
    }
    let mut blocks = HashMap::with_capacity(14_000);
    for (piece, room) in native.pieces.iter().zip(&model.rooms) {
        let mut brush = Brush {
            piece,
            blocks: &mut blocks,
            bounds: &parts[piece.id],
        };
        match piece.name.as_str() {
            "monument/building" => shell::exterior(&mut brush),
            "monument/wing" => shell::wing(&mut brush, room.design),
            "monument/penthouse" => shell::penthouse(&mut brush),
            _ => rooms::maze(&mut brush, room, &model.openings)?,
        }
    }
    Ok(Layout::new(native, parts, blocks))
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/seed_map/src/structure/monument.rs"]
mod tests;
