// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Draw the perimeter of each merged room and retain the doors in its constituent cells.

use super::{BRICK, Brush, DARK, GOLD, LIGHT, Room, SPONGE, STONE};

const DOWN: u8 = 1;
const UP: u8 = 2;
const BACK: u8 = 4;
const FRONT: u8 = 8;
const LEFT: u8 = 16;
const RIGHT: u8 = 32;

fn cells(name: &str) -> Result<[i32; 3], String> {
    Ok(match name {
        "monument/core" => [2, 2, 2],
        "monument/double_xy" => [2, 2, 1],
        "monument/double_yz" => [1, 2, 2],
        "monument/double_z" => [1, 1, 2],
        "monument/double_x" => [2, 1, 1],
        "monument/double_y" => [1, 2, 1],
        "monument/entry" | "monument/simple" | "monument/sponge" => [1; 3],
        _ => return Err(format!("Unknown monument room {name}")),
    })
}

pub(super) fn maze(brush: &mut Brush<'_>, room: &Room, openings: &[u8]) -> Result<(), String> {
    let first = usize::try_from(room.cell).map_err(|_| "Missing monument cell")?;
    let [w, h, d] = cells(&brush.piece.name)?;
    let last = [8 * w - 1, 4 * h - 1, 8 * d - 1];
    brush.clear([0; 3], last);
    brush.fill([0; 3], [last[0], 0, last[2]], STONE);
    let entrance = u8::from(brush.piece.name == "monument/entry") * FRONT;
    for [x, y, z] in super::cuboid([0; 3], [w - 1, h - 1, d - 1]) {
        let i = first + (x + 5 * z + 25 * y) as usize;
        let mask = *openings.get(i).ok_or("Monument cell outside grid")?;
        cell(brush, [8 * x, 4 * y, 8 * z], last, mask | entrance);
    }
    match brush.piece.name.as_str() {
        "monument/core" => vault(brush),
        "monument/sponge" => sponges(brush, room),
        "monument/simple" => columns(brush, room),
        _ => {}
    }
    Ok(())
}

fn cell(brush: &mut Brush<'_>, [x, y, z]: [i32; 3], [x1, y1, z1]: [i32; 3], mask: u8) {
    if y == 0 && mask & DOWN != 0 {
        brush.clear([x + 3, y, z + 3], [x + 4, y, z + 4]);
    }
    if y + 3 == y1 && mask & UP != 0 {
        brush.clear([x + 3, y + 4, z + 3], [x + 4, y + 4, z + 4]);
    }
    for (edge, outside, x0, z0, dx, dz) in [
        (LEFT, x == 0, x, z, 0, 1),
        (RIGHT, x + 7 == x1, x + 7, z, 0, 1),
        (FRONT, z == 0, x, z, 1, 0),
        (BACK, z + 7 == z1, x, z + 7, 1, 0),
    ] {
        if !outside {
            continue;
        }
        // On the upper storey, extend each wall through the shared floor.
        let point = |offset, height| [x0 + dx * offset, y + height, z0 + dz * offset];
        brush.fill(point(0, i32::from(y == 0)), point(7, 3), BRICK);
        brush.fill(point(0, 2), point(7, 2), DARK);
        if mask & edge != 0 {
            brush.clear(point(3, 1), point(4, 2));
        }
    }
}

fn vault(brush: &mut Brush<'_>) {
    brush.fill([6, 3, 6], [9, 6, 9], DARK);
    brush.fill([7, 4, 7], [8, 5, 8], GOLD);
    for x in [5, 10] {
        for z in [5, 10] {
            brush.fill([x, 1, z], [x, 7, z], BRICK);
            brush.put([x, 3, z], LIGHT);
            brush.put([x, 6, z], LIGHT);
        }
    }
}

fn sponges(brush: &mut Brush<'_>, room: &Room) {
    for (y, mask) in [2, 3].into_iter().zip(room.sponges) {
        for k in (0..36).filter(|k| mask & (1 << k) != 0) {
            brush.put([1 + k % 6, y, 1 + k / 6], SPONGE);
        }
    }
}

fn columns(brush: &mut Brush<'_>, room: &Room) {
    let material = if room.design == 2 { DARK } else { LIGHT };
    let distance = if room.design == 1 { 2 } else { 1 };
    for x in [distance, 7 - distance] {
        for z in [distance, 7 - distance] {
            brush.fill([x, 1, z], [x, 3, z], BRICK);
            brush.put([x, 2, z], material);
        }
    }
    for k in 0..4 {
        if room.pillar & (1 << k) != 0 {
            let x = 3 + k % 2;
            let z = 3 + k / 2;
            brush.fill([x, 1, z], [x, 3, z], BRICK);
            brush.put([x, 2, z], STONE);
        }
    }
}
