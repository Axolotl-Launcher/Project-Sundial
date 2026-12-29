// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The outline stays within the generator's bounding boxes. Open water and
//! the variable-height foundations below the seafloor are left transparent.

use super::{BRICK, Brush, DARK, LIGHT, STONE};

pub(super) fn exterior(brush: &mut Brush<'_>) {
    brush.fill([0, 0, 0], [57, 0, 57], STONE);
    for x in [0, 33] {
        wing_roof(brush, x);
    }
    approach(brush);
    for y in 1..=8 {
        let inset = (y - 1) / 2;
        let color = if y % 2 == 0 { BRICK } else { STONE };
        let z = 57 - inset;
        for x in [inset, 57 - inset] {
            brush.fill([x, y, 21], [x, y, z], color);
        }
        brush.fill([inset, y, z], [57 - inset, y, z], color);
    }
    brush.fill([3, 8, 21], [54, 8, 54], STONE);
    for z in (23..54).step_by(5) {
        for x in [4, 53] {
            brush.put([x, 9, z], BRICK);
            brush.put([x, 10, z], LIGHT);
        }
    }
    brush.rim([7, 21, 50, 52], 9, BRICK);
    brush.rim([9, 21, 48, 50], 10, BRICK);
    for i in 0..4 {
        brush.rim([11 + i, 20, 46 - i, 46 - i], 9 + i, BRICK);
    }
    brush.fill([15, 12, 21], [42, 12, 42], STONE);
    brush.rim([15, 21, 42, 42], 13, BRICK);
    for i in 0..5 {
        let a = 18 + i;
        let b = 57 - a;
        brush.rim([a, a.max(21), b, b], 13 + i, BRICK);
    }
    crown(brush);
}

fn wing_roof(brush: &mut Brush<'_>, x: i32) {
    for i in 0..5 {
        let z = i * 2;
        brush.rim([x + i, z, x + 24 - i, 21], 1 + i, BRICK);
        brush.rim([x + i, z, x + 24 - i, 21], 2 + i, STONE);
    }
    brush.fill([x + 4, 6, 9], [x + 20, 6, 21], STONE);
    for i in 0..4 {
        brush.rim([x + 5 + i, 10 + i, x + 19 - i, 21], 6 + i, BRICK);
    }
    brush.fill([x + 9, 9, 14], [x + 15, 9, 21], STONE);
    for z in [11, 15, 19] {
        for dx in [4, 20] {
            brush.put([x + dx, 7, z], BRICK);
            brush.put([x + dx, 8, z], LIGHT);
        }
    }
}

fn approach(brush: &mut Brush<'_>) {
    for z in [5, 9, 13, 17] {
        for x in [25, 32] {
            brush.fill([x, 1, z], [x, 5, z], BRICK);
            brush.put([x, 4, z], LIGHT);
        }
        brush.fill([26, 5, z], [31, 5, z], BRICK);
        brush.fill([27, 6, z], [30, 6, z], BRICK);
    }
    for y in 1..=12 {
        let inset = (y - 1) / 2;
        brush.fill([14 + inset, y, 21], [43 - inset, y, 21], STONE);
        brush.put([14 + inset, y, 20], BRICK);
        brush.put([43 - inset, y, 20], BRICK);
    }
    for i in 0..=4 {
        for x in [24 + i, 33 - i] {
            brush.put([x, 5 + i, 20], DARK);
            brush.put([x, 6 + i, 20], BRICK);
        }
    }
    brush.fill([28, 6, 20], [29, 7, 20], LIGHT);
    brush.clear([26, 1, 20], [31, 3, 21]);
}

fn crown(brush: &mut Brush<'_>) {
    brush.fill([22, 18, 22], [35, 18, 35], STONE);
    for i in 0..4 {
        brush.rim([22 + i, 22 + i, 35 - i, 35 - i], 18 + i, BRICK);
    }
    brush.fill([26, 21, 26], [31, 21, 31], DARK);
    for x in [26, 31] {
        for z in [26, 31] {
            brush.put([x, 21, z], LIGHT);
            brush.put([x, 22, z], BRICK);
        }
    }
}

pub(super) fn wing(brush: &mut Brush<'_>, design: u8) {
    let (height, depth) = if design == 0 { (2, 16) } else { (5, 13) };
    brush.fill(
        [6, height - 1, depth - 4],
        [16, height - 1, depth + 4],
        STONE,
    );
    brush.rim([6, depth - 4, 16, depth + 4], height - 1, DARK);
    for x in [7, 15] {
        for z in [depth - 3, depth + 3] {
            brush.fill([x, 0, z], [x, 5, z], BRICK);
            brush.put([x, height, z], LIGHT);
        }
    }
    if design == 0 {
        for i in 0..4 {
            brush.fill([8 + i, 1 + i, 10 + i], [14 - i, 1 + i, 10 + i], BRICK);
        }
    } else {
        brush.fill([9, 0, 11], [13, 3, 15], DARK);
    }
}

pub(super) fn penthouse(brush: &mut Brush<'_>) {
    brush.fill([0, 0, 0], [13, 0, 13], BRICK);
    brush.clear([6, 0, 3], [7, 0, 4]);
    for y in 1..=4 {
        brush.rim([0, 0, 13, 13], y, if y == 2 { DARK } else { STONE });
    }
    for x in [2, 11] {
        for z in [2, 6, 10] {
            brush.fill([x, 1, z], [x, 4, z], BRICK);
            brush.put([x, 2, z], LIGHT);
        }
    }
}
