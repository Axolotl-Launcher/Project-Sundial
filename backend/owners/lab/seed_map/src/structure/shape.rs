// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Schematic block geometry. Connected sides are ordered north, east, south, west.

use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
pub enum BlockShape {
    #[default]
    Cube,
    LowerSlab,
    UpperSlab,
    Carpet,
    Chain,
    Fence(u8),
    Pane(u8),
    Bars(u8),
    /// Each set bit fills one high quarter, clockwise from the north-east.
    Stairs {
        corners: u8,
        inverted: bool,
    },
}

impl BlockShape {
    pub(super) fn oriented(self, mirror: u8, rotation: i32) -> Self {
        let turn = |bits, corners| turn_sides(bits, corners, mirror, rotation);
        match self {
            Self::Fence(sides) => Self::Fence(turn(sides, false)),
            Self::Pane(sides) => Self::Pane(turn(sides, false)),
            Self::Bars(sides) => Self::Bars(turn(sides, false)),
            Self::Stairs { corners, inverted } => Self::Stairs {
                corners: turn(corners, true),
                inverted,
            },
            other => other,
        }
    }
}

fn turn_sides(bits: u8, corners: bool, mirror: u8, rotation: i32) -> u8 {
    let angle = (rotation / 90).rem_euclid(4);
    let mut result = 0;
    for i in 0..4 {
        if bits & (1 << i) == 0 {
            continue;
        }
        // Mirror across Z or X before rotating around the template origin.
        let mirrored = match mirror {
            1 => 2 - i - i32::from(corners),
            2 => -i - i32::from(corners),
            _ => i,
        };
        result |= 1 << (mirrored + angle).rem_euclid(4);
    }
    result
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/seed_map/src/structure/shape.rs"]
mod tests;
