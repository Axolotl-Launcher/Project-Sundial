// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Oriented masonry in a water-filled monument. The foundations below the
//! building depend on the seafloor and stay outside the schematic.

use super::{BRICK, Brush, Color, DARK, LIGHT, Position, STONE};

const LAST: i32 = 57;

impl Brush<'_> {
    /// Reflect the west half across the seam between columns 28 and 29.
    fn paired(&mut self, from: Position, to: Position, color: Color) {
        self.fill(from, to, color);
        self.fill(
            [LAST - to[0], from[1], from[2]],
            [LAST - from[0], to[1], to[2]],
            color,
        );
    }

    fn pair(&mut self, at: Position, color: Color) {
        self.paired(at, at, color);
    }
}

pub(super) fn exterior(brush: &mut Brush<'_>) {
    foundation(brush);
    terraces(brush);
    approach(brush);
    buttresses(brush);
    crown(brush);
}

fn foundation(brush: &mut Brush<'_>) {
    brush.fill([0, 0, 21], [57, 0, 57], STONE);
    brush.paired([0, 0, 0], [24, 0, 20], STONE);
    // Four-block pads at nine-block intervals skip the front entrance.
    for i in 0..=6 {
        let offset = i * 9;
        brush.paired([0, 0, offset], [3, 0, offset + 3], BRICK);
        brush.fill([offset, 0, 54], [offset + 3, 0, 57], BRICK);
        if i != 3 {
            brush.fill([offset, 0, 0], [offset + 3, 0, 3], BRICK);
        }
    }
    for (x, z, top) in [(12, 12, 7), (5, 52, 3)] {
        brush.paired([x - 1, 1, z], [x + 1, top, z], STONE);
        brush.paired([x, 1, z - 1], [x, top, z + 1], STONE);
    }
}

fn terraces(brush: &mut Brush<'_>) {
    // The first two courses rise around the wings. The third steps back
    // to span the central maze. Each terrace is hollow under its ledge.
    for i in 0..4 {
        let y = 1 + i;
        let end = LAST - i;
        eaves(brush, i, y, end);
        brush.fill([i, y, end], [end, y, end], BRICK);
        eaves(brush, 7 + i, y + 4, 54);
        let back = if i == 3 { BRICK } else { STONE };
        brush.fill([8 + i, y + 4, 54], [49 - i, y + 4, 54], back);
        brush.rim([14 + i, 21, 43 - i, 43 - i], y + 8, BRICK);
    }
    brush.paired([4, 4, 4], [20, 4, 6], STONE);
    brush.paired([4, 4, 7], [6, 4, 53], STONE);
    brush.paired([18, 4, 7], [20, 4, 20], STONE);
    brush.paired([11, 8, 11], [13, 8, 43], STONE);
    brush.fill([11, 8, 44], [46, 8, 53], STONE);
    brush.paired([18, 12, 22], [20, 12, 36], STONE);
    brush.fill([18, 12, 37], [39, 12, 39], STONE);
}

fn eaves(brush: &mut Brush<'_>, x: i32, y: i32, end: i32) {
    brush.paired([x, y, x], [x, y, end], BRICK);
    brush.paired([x, y, x], [24 - x, y, x], BRICK);
    brush.paired([24 - x, y, x], [24 - x, y, 20], BRICK);
}

fn approach(brush: &mut Brush<'_>) {
    // Four illuminated arches lead up to the stepped opening in the facade.
    for z in [5, 9, 13, 17] {
        brush.paired([24, 2, z], [24, 4, z], BRICK);
        brush.paired([22, 4, z], [23, 4, z], BRICK);
        brush.pair([25, 5, z], BRICK);
        brush.pair([26, 5, z], LIGHT);
        brush.pair([26, 6, z], BRICK);
        brush.fill([27, 6, z], [30, 6, z], STONE);
    }
    for y in 1..=4 {
        brush.pair([24 + y, y, 21], BRICK);
        if y > 1 {
            brush.paired([25 - y, y, 21], [23 + y, y, 21], STONE);
        }
    }
    brush.pair([28, 4, 20], BRICK);
    for (y, x) in (5..=12).zip([17, 16, 15, 15, 15, 16, 17, 21]) {
        brush.fill([x, y, 21], [LAST - x, y, 21], STONE);
    }
    for x in [18, 20, 22] {
        brush.paired([x, 8, 21], [x, 9, 21], DARK);
    }
    for span in [6, 9, 12] {
        for y in span..=12 {
            brush.pair([28 + span - y, y, 21], DARK);
        }
    }
}

fn buttresses(brush: &mut Brush<'_>) {
    for z in (5..=50).step_by(3).chain([52]) {
        brush.pair([5, 5, z], BRICK);
    }
    for x in [8, 11, 14, 17, 19] {
        brush.pair([x, 5, 5], BRICK);
    }
    for z in (7..=19).step_by(3) {
        brush.pair([19, 5, z], BRICK);
    }
    for z in (12..=42).step_by(3) {
        brush.pair([12, 9, z], BRICK);
    }
    for z in [45, 52] {
        for x in (12..=27).step_by(3) {
            brush.pair([x, 9, z], BRICK);
        }
    }
    for x in [12, 18, 24] {
        for z in [47, 50] {
            brush.pair([x, 9, z], BRICK);
            brush.pair([x, 11, z], BRICK);
        }
        brush.paired([x, 10, 45], [x, 10, 46], BRICK);
        brush.paired([x, 10, 51], [x, 10, 52], BRICK);
        brush.paired([x, 12, 48], [x, 12, 49], BRICK);
    }
}

fn crown(brush: &mut Brush<'_>) {
    for z in (23..=38).step_by(3) {
        brush.pair([19, 13, z], BRICK);
    }
    for x in [21, 24, 27] {
        brush.pair([x, 13, 38], BRICK);
    }
    for i in 0..4 {
        brush.rim([21 + i, 21 + i, 36 - i, 36 - i], 13 + i, BRICK);
    }
    brush.fill([25, 16, 25], [32, 16, 32], STONE);
    brush.rim([27, 27, 30, 30], 21, STONE);
    for z in [25, 32] {
        brush.paired([25, 17, z], [25, 19, z], BRICK);
        let step = if z == 25 { 1 } else { -1 };
        brush.pair([26, 20, z + step], BRICK);
        brush.pair([27, 20, z + 2 * step], LIGHT);
        brush.pair([27, 21, z + 2 * step], BRICK);
    }
}

pub(super) fn wing(brush: &mut Brush<'_>, design: u8) {
    if design == 0 {
        lower_wing(brush);
    } else {
        upper_wing(brush);
    }
}

fn lower_wing(brush: &mut Brush<'_>) {
    brush.fill([6, 0, 6], [16, 0, 20], BRICK);
    brush.fill([9, 0, 5], [13, 0, 5], BRICK);
    brush.fill([10, 0, 7], [12, 0, 7], DARK);
    brush.fill([6, 1, 18], [16, 1, 20], BRICK);
    brush.fill([9, 2, 19], [13, 2, 20], BRICK);
    brush.fill([10, 3, 20], [12, 3, 20], BRICK);
    for (wall, edge, pillar) in [(6, 7, 8), (16, 15, 14)] {
        brush.fill([wall, 1, 6], [wall, 3, 20], BRICK);
        brush.fill([edge, 1, 6], [edge, 1, 20], BRICK);
        brush.fill([pillar, 0, 10], [pillar, 0, 12], DARK);
        for z in [9, 12, 15, 18] {
            brush.put([wall, 3, z], LIGHT);
        }
    }
    for x in [6, 13] {
        brush.fill([x, 1, 6], [x + 3, 3, 6], BRICK);
        brush.fill([x, 1, 7], [x + 3, 1, 7], BRICK);
    }
    for x in [6, 15] {
        brush.fill([x, 0, 21], [x + 1, 4, 21], BRICK);
    }
    for x in [9, 13] {
        brush.put([x, 7, 20], BRICK);
    }
    for x in [8, 14] {
        brush.put([x, 3, 6], LIGHT);
    }
    for x in [10, 12] {
        for z in [10, 12] {
            brush.put([x, 0, z], LIGHT);
        }
    }
    for x in [4, 18] {
        for z in [4, 18] {
            brush.fill([x, 0, z], [x, 2, z], BRICK);
            brush.put([x, 1, z], LIGHT);
        }
    }
}

fn upper_wing(brush: &mut Brush<'_>) {
    brush.fill([7, 3, 7], [15, 3, 14], BRICK);
    brush.fill([9, 3, 18], [13, 3, 20], BRICK);
    for x in [8, 14] {
        brush.fill([x, 3, 8], [x, 3, 13], DARK);
        for z in [7, 14] {
            brush.fill([x, 0, z], [x, 2, z], BRICK);
        }
    }
    for x in [9, 13] {
        brush.fill([x, 0, 18], [x, 2, 18], BRICK);
        brush.fill([x, 4, 20], [x, 6, 20], BRICK);
        brush.put([x, 5, 20], LIGHT);
    }
    for x in [10, 12] {
        for z in [10, 12] {
            brush.fill([x, 0, z], [x, 6, z], BRICK);
            brush.put([x, 0, z], LIGHT);
            brush.put([x, 4, z], LIGHT);
        }
    }
}

pub(super) fn penthouse(brush: &mut Brush<'_>) {
    // The floor replaces the central patch of the maze ceiling. Its access
    // shaft is two blocks wide and faces the entrance.
    brush.fill([0, -1, 0], [13, -1, 13], STONE);
    brush.fill([2, -1, 2], [11, -1, 11], BRICK);
    brush.clear([6, -1, 3], [7, -1, 4]);
    brush.fill([6, -1, 7], [7, -1, 8], DARK);
    brush.rim([0, 0, 13, 13], 0, BRICK);
    for i in [2, 5, 8, 11] {
        brush.put([i, 0, 0], LIGHT);
        brush.put([0, 0, i], LIGHT);
        brush.put([13, 0, i], LIGHT);
    }
    for x in [3, 10] {
        brush.fill([x - 1, 0, 3], [x + 1, 0, 8], BRICK);
        brush.fill([x, 0, 3], [x, 0, 7], DARK);
        for z in [2, 5, 8] {
            brush.fill([x, 0, z], [x, 2, z], BRICK);
        }
    }
    for x in [5, 8] {
        brush.put([x, 0, 8], BRICK);
        brush.fill([x, 1, 10], [x, 2, 10], BRICK);
    }
    for i in 0..3 {
        brush.fill([2 + i, 0, 9 + i], [11 - i, 0, 9 + i], BRICK);
    }
    brush.fill([6, 0, 10], [7, 0, 10], DARK);
}
