// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn greedy_rectangles_preserve_layer_and_material_boundaries() {
    let mut tiles = Vec::new();
    for (x, y) in (0..8).flat_map(|x| (0..6).map(move |y| (x, y))) {
        let face = BlockFace {
            at: [x, y, 20],
            side: 4,
            texture: u8::from(y >= 3),
            mask: if x < 4 { 1 } else { 2 },
            opacity: 255,
        };
        tiles.push(Tile {
            face,
            extent: [1, 1],
        });
    }
    merge(&mut tiles, 0);
    merge(&mut tiles, 1);
    assert_eq!(tiles.len(), 4);
    assert!(tiles.iter().all(|tile| tile.extent == [4, 3]));
}
