// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Expand the room graph one cell at a time, keeping interior walls out of merged rooms.

use super::{BRICK, Brush, DARK, LIGHT, Position, Room, SPONGE, STONE};

mod galleries;

const DOWN: u8 = 1;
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
    let cell = i32::from(room.cell);
    if cell % 5 + w > 5 || cell / 5 % 5 + d > 5 || cell / 25 + h > 3 {
        return Err("Monument room crosses grid boundary".into());
    }
    let last = [8 * w - 1, 4 * h - 1, 8 * d - 1];
    let mask = *openings.get(first).ok_or("Monument cell outside grid")?;
    if brush.piece.name == "monument/core" {
        galleries::vault(brush);
        return Ok(());
    }
    let atrium = brush.piece.name == "monument/double_y";
    let entry = brush.piece.name == "monument/entry";
    let simple = brush.piece.name == "monument/simple";
    let dark = brush.piece.name == "monument/sponge" || (simple && room.design == 2);
    if !atrium {
        perimeter(brush, last, dark);
    }
    if entry {
        entrance(brush);
    }
    for [x, y, z] in super::cuboid([0; 3], [w - 1, h - 1, d - 1]) {
        let i = first + (x + 5 * z + 25 * y) as usize;
        let mask = *openings.get(i).ok_or("Monument cell outside grid")?;
        let origin = [8 * x, 4 * y, 8 * z];
        if y == 0 {
            floor(brush, origin, mask);
        }
        if y == h - 1 && openings.get(i + 25).is_none_or(|&cell| cell == 0) {
            roof(brush, origin, last);
        }
        let front = if entry { FRONT } else { 0 };
        doorways(brush, origin, last, mask | front, room.design);
    }
    match brush.piece.name.as_str() {
        "monument/sponge" => sponges(brush, room),
        "monument/simple" => simple_room(brush, room, mask),
        "monument/double_x" => galleries::across(brush),
        "monument/double_z" => galleries::lengthwise(brush),
        "monument/double_y" => galleries::atrium(brush),
        "monument/double_xy" => galleries::arches(brush),
        "monument/double_yz" => {
            galleries::landings(brush, openings[first + 25], openings[first + 30])
        }
        _ => {}
    }
    Ok(())
}

fn floor(brush: &mut Brush<'_>, [x, y, z]: Position, mask: u8) {
    brush.fill([x, y, z], [x + 7, y, z + 7], STONE);
    if mask & DOWN == 0 {
        return;
    }
    brush.fill([x + 2, y, z + 3], [x + 5, y, z + 4], BRICK);
    brush.fill([x + 3, y, z + 2], [x + 4, y, z + 5], BRICK);
    brush.clear([x + 3, y, z + 3], [x + 4, y, z + 4]);
}

fn roof(brush: &mut Brush<'_>, [x, _, z]: Position, [x1, y1, z1]: Position) {
    let min = [x.max(1), y1 + 1, z.max(1)];
    let max = [(x + 7).min(x1 - 1), y1 + 1, (z + 7).min(z1 - 1)];
    brush.ceiling(min, max);
}

fn perimeter(brush: &mut Brush<'_>, [x, top, z]: Position, dark: bool) {
    let stripe = if dark { DARK } else { STONE };
    for y in 1..=top {
        brush.rim([0, 0, x, z], y, if y % 4 == 2 { stripe } else { BRICK });
    }
    if dark {
        for edge in [0, 7] {
            brush.fill([3, 1, edge], [4, 1, edge], DARK);
            brush.fill([edge, 1, 3], [edge, 1, 4], DARK);
        }
    }
}

fn entrance(brush: &mut Brush<'_>) {
    for y in 1..=3 {
        brush.fill([0, y, 0], [y - 1, y, 7], BRICK);
        brush.fill([8 - y, y, 0], [7, y, 7], BRICK);
    }
    brush.fill([0, 2, 0], [7, 2, 0], BRICK);
    brush.fill([0, 2, 7], [7, 2, 7], BRICK);
    brush.clear([3, 3, 0], [4, 3, 0]);
}

fn doorways(
    brush: &mut Brush<'_>,
    [x, y, z]: Position,
    [x1, _, z1]: Position,
    mask: u8,
    design: u8,
) {
    for (edge, outer, x0, z0, dx, dz) in [
        (LEFT, x == 0, x, z, 0, 1),
        (RIGHT, x + 7 == x1, x + 7, z, 0, 1),
        (FRONT, z == 0, x, z, 1, 0),
        (BACK, z + 7 == z1, x, z + 7, 1, 0),
    ] {
        if !outer {
            continue;
        }
        let point = |offset, height| [x0 + dx * offset, y + height, z0 + dz * offset];
        let open = mask & edge != 0;
        if brush.piece.name == "monument/double_y" {
            galleries::arch(brush, point, open);
        } else if !open {
            continue;
        } else if brush.piece.name == "monument/simple" && design == 1 {
            brush.clear(point(2, 1), point(5, 3));
        } else if brush.piece.name == "monument/entry" && dx == 0 {
            brush.clear([x0.min(6), 1, 3], [x0.max(1), 2, 4]);
        } else {
            brush.clear(point(3, 1), point(4, 2));
        }
    }
}

fn simple_room(brush: &mut Brush<'_>, room: &Room, mask: u8) {
    if room.design == 0 {
        corners(brush, mask);
    } else if room.design == 1 {
        for (x, z, x0, z0) in [(2, 2, 0, 0), (2, 5, 0, 7), (5, 2, 7, 0), (5, 5, 7, 7)] {
            brush.fill([x, 1, z], [x, 3, z], BRICK);
            brush.put([x, 2, z], LIGHT);
            brush.put([x0, 2, z0], BRICK);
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

fn corners(brush: &mut Brush<'_>, mask: u8) {
    for (x, z) in [(0, 0), (0, 5), (5, 0), (5, 5)] {
        for y in [1, 3] {
            brush.fill([x, y, z], [x + 2, y, z + 2], BRICK);
        }
        brush.put([x + 1, 2, z + 1], LIGHT);
    }
    for (side, x, z, dx, dz) in [
        (FRONT, 3, 1, 1, 0),
        (BACK, 3, 6, 1, 0),
        (LEFT, 1, 3, 0, 1),
        (RIGHT, 6, 3, 0, 1),
    ] {
        if mask & side != 0 {
            continue;
        }
        for y in [1, 3] {
            brush.fill([x, y, z], [x + dx, y, z + dz], BRICK);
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
