// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Interior supports and lighting in merged monument cells.

use super::super::GOLD;
use super::{BRICK, Brush, DARK, LEFT, LIGHT, Position, RIGHT, STONE};

pub(super) fn across(brush: &mut Brush<'_>) {
    for y in [1, 3] {
        brush.fill([5, y, 1], [10, y, 4], BRICK);
    }
    brush.fill([6, 2, 1], [9, 2, 3], STONE);
    for x in [6, 9] {
        brush.put([x, 2, 3], LIGHT);
    }
}

pub(super) fn lengthwise(brush: &mut Brush<'_>) {
    for x in [1, 6] {
        for z in [1, 13] {
            brush.fill([x, 1, z], [x, 1, z + 1], BRICK);
            brush.fill([x, 3, z], [x, 3, z + 1], BRICK);
        }
    }
    for z in [6, 9] {
        brush.fill([2, 2, z], [5, 2, z], BRICK);
    }
    for x in [2, 5] {
        brush.fill([x, 2, 6], [x, 2, 9], BRICK);
        for z in [6, 9] {
            brush.fill([x, 1, z], [x, 3, z], BRICK);
        }
        for z in [5, 10] {
            brush.put([x, 2, z], LIGHT);
            brush.put([x, 3, z], BRICK);
        }
    }
}

pub(super) fn arch(brush: &mut Brush<'_>, at: impl Fn(i32, i32) -> Position, open: bool) {
    if open {
        for x in [2, 5] {
            brush.fill(at(x, 1), at(x, 3), BRICK);
        }
        brush.fill(at(3, 3), at(4, 3), BRICK);
    } else {
        brush.fill(at(0, 1), at(7, 3), BRICK);
        brush.fill(at(0, 2), at(7, 2), STONE);
    }
}

pub(super) fn atrium(brush: &mut Brush<'_>) {
    brush.rim([0, 0, 7, 7], 4, BRICK);
    for (x, arm) in [(2, 1), (5, 6)] {
        for (z, end) in [(2, 1), (5, 6)] {
            brush.put([x, 4, z], BRICK);
            brush.put([x, 4, end], BRICK);
            brush.put([arm, 4, z], BRICK);
        }
    }
}

pub(super) fn arches(brush: &mut Brush<'_>) {
    for x in [2, 13] {
        brush.fill([x, 1, 3], [x, 7, 4], BRICK);
    }
    for x in [5, 10] {
        brush.fill([x, 1, 3], [x, 4, 4], BRICK);
    }
    for x in [6, 9] {
        brush.fill([x, 4, 3], [x, 4, 4], BRICK);
    }
    brush.fill([5, 7, 3], [10, 7, 4], BRICK);
    for z in [2, 5] {
        brush.fill([3, 1, z], [4, 7, z], BRICK);
        brush.fill([11, 1, z], [12, 7, z], BRICK);
        brush.fill([5, 7, z], [10, 7, z], BRICK);
        brush.put([6, 6, z], BRICK);
        brush.put([9, 6, z], BRICK);
        for x in [5, 10] {
            brush.fill([x, 5, z], [x, 6, z], BRICK);
            brush.put([x, 4, z], LIGHT);
        }
    }
}

/// A door on the upper storey adds a platform supported from below.
pub(super) fn landings(brush: &mut Brush<'_>, front: u8, back: u8) {
    brush.fill([3, 1, 7], [4, 7, 8], DARK);
    for y in [2, 6] {
        brush.fill([3, y, 7], [4, y, 8], LIGHT);
    }
    for (z, mask) in [(2, front), (10, back)] {
        let doors = [(LEFT, 1, 1), (RIGHT, 6, 5)];
        for (_, x, start) in doors.into_iter().filter(|(bit, _, _)| mask & bit != 0) {
            brush.fill([start, 4, z], [start + 1, 4, z + 3], BRICK);
            brush.fill([x, 1, z], [x, 3, z], BRICK);
            brush.fill([x, 1, z + 3], [x, 3, z + 3], BRICK);
        }
    }
}

pub(super) fn vault(brush: &mut Brush<'_>) {
    brush.fill([0; 3], [15, 0, 15], STONE);
    brush.ceiling([1, 8, 0], [14, 8, 14]);
    brush.rim([0, 0, 15, 15], 7, BRICK);
    for y in 1..=6 {
        let material = if y == 2 || y == 6 { STONE } else { BRICK };
        brush.fill([0, y, 15], [15, y, 15], material);
        for (start, end) in [(0, 1), (6, 9), (14, 15)] {
            brush.fill([start, y, 0], [end, y, 0], material);
            brush.fill([0, y, start], [0, y, end], material);
            brush.fill([15, y, start], [15, y, end], material);
        }
    }
    brush.fill([6, 3, 6], [9, 6, 9], DARK);
    brush.fill([7, 4, 7], [8, 5, 8], GOLD);
    for (x, side) in [(2, 3), (13, 12)] {
        for (z, end) in [(2, 3), (13, 12)] {
            brush.put([x, 1, z], BRICK);
            brush.put([x, 1, end], BRICK);
            brush.put([side, 1, z], BRICK);
        }
    }
    for (x, inner) in [(5, 6), (10, 9)] {
        for (z, middle) in [(5, 6), (10, 9)] {
            brush.fill([x, 2, z], [x, 7, z], BRICK);
            brush.fill([inner, 1, z], [inner, 2, z], BRICK);
            brush.fill([x, 1, middle], [x, 2, middle], BRICK);
            brush.put([inner, 3, middle], LIGHT);
            brush.put([inner, 6, middle], LIGHT);
        }
        for (start, end) in [(1, 6), (9, 14)] {
            brush.fill([x, 7, start], [x, 7, end], BRICK);
            brush.fill([start, 7, x], [end, 7, x], BRICK);
        }
    }
}
