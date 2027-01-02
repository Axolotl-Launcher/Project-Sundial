// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn occupies(shape: BlockShape, point: Corner) -> bool {
    let mut occupied = false;
    boxes(shape, |a, b| {
        occupied |= (0..3).all(|i| (a[i]..b[i]).contains(&point[i]));
    });
    occupied
}

#[test]
fn cage_rails_leave_gaps_and_only_join_connected_faces() {
    let fence = BlockShape::Fence(0b0101);
    assert!(occupies(fence, [7, 2, 7]));
    assert!(!occupies(fence, [8, 2, 15]));
    assert!(occupies(fence, [8, 7, 15]));
    assert!(occupies(fence, [8, 12, 0]));
    assert!(!occupies(fence, [15, 7, 8]));
    assert!(occupies(BlockShape::Pane(0b0010), [15, 7, 8]));
}

#[test]
fn inverted_corner_stairs_do_not_cover_the_empty_quarters() {
    let step = BlockShape::Stairs {
        corners: 1,
        inverted: true,
    };
    assert!(occupies(step, [0, 8, 15]));
    assert!(!occupies(step, [0, 7, 15]));
    assert!(occupies(step, [15, 7, 0]));
    assert!(!occupies(BlockShape::UpperSlab, [0, 7, 0]));
    assert!(occupies(BlockShape::Carpet, [0, 0, 0]));
    assert!(!occupies(BlockShape::Carpet, [0, 1, 0]));
}
