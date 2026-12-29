// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use serde_json::json;

fn example(room: &str, rotation: i32, doors: u8) -> Native {
    let mut openings = vec![0_u8; 75];
    openings[2] = doors;
    serde_json::from_value(json!({
        "pieces": [{
            "name": format!("monument/{room}"), "position": [0,39,0],
            "rotation": rotation, "min": [-16,39,-16], "max": [16,46,16]
        }],
        "monument": {
            "openings": openings,
            "rooms": [{"cell": 2, "design": 0, "pillar": 0, "sponges": [1, (1_u64 << 35) | 1]}]
        }
    }))
    .unwrap()
}

#[test]
fn rotated_rooms_use_the_worker_origin_and_both_sponge_masks() {
    for (rotation, x, z) in [(0, 1, -1), (90, 1, 1), (180, 1, 1), (270, -1, 1)] {
        let layout = assemble(example("sponge", rotation, 1)).unwrap();
        let wet: Vec<_> = layout
            .blocks
            .iter()
            .filter(|b| b.color == SPONGE)
            .map(|b| b.at)
            .collect();
        assert_eq!(wet.len(), 3);
        assert!(wet.contains(&[x, 41, z]));
        assert!(wet.contains(&[x, 42, z]));
        assert!(wet.contains(&[6 * x, 42, 6 * z]));
        assert!(!layout.blocks.iter().any(|b| b.at == [3 * x, 39, 3 * z]));
    }
}

#[test]
fn entry_and_merged_rooms_keep_their_openings() {
    let entry = assemble(example("entry", 180, 32)).unwrap();
    let solid = |p| entry.blocks.iter().any(|b| b.at == p);
    assert!(!solid([7, 40, 3]));
    assert!(solid([0, 40, 3]));
    assert!(!solid([4, 40, 0]));
    let double = assemble(example("double_x", 90, 4)).unwrap();
    let solid = |p| double.blocks.iter().any(|b| b.at == p);
    assert!(!solid([7, 41, 3]));
    assert!(solid([7, 41, 11]));
    // The central arch fills the front half and leaves the passage behind it open.
    assert!(solid([3, 41, 7]));
    assert!(solid([3, 41, 8]));
    assert!(!solid([5, 41, 7]));
    assert!(!solid([5, 41, 8]));
    let core = assemble(example("core", 180, 0)).unwrap();
    assert_eq!(core.blocks.iter().filter(|b| b.color == GOLD).count(), 8);
}

#[test]
fn incomplete_room_data_is_reported() {
    let mut native = example("simple", 90, 4);
    native.monument.as_mut().unwrap().rooms.clear();
    assert!(assemble(native).is_err());
    let mut native = example("double_y", 90, 4);
    native.monument.as_mut().unwrap().rooms[0].cell = 70;
    assert!(assemble(native).is_err());
    let mut native = example("double_x", 180, 4);
    native.monument.as_mut().unwrap().rooms[0].cell = 4;
    assert!(assemble(native).is_err());
}

fn color(layout: &Layout, at: Position) -> Option<Color> {
    layout
        .blocks
        .iter()
        .find(|block| block.at == at)
        .map(|block| block.color)
}

#[test]
fn exterior_leaves_the_entrance_open_and_lights_the_archways() {
    let layout = assemble(example("building", 180, 0)).unwrap();
    assert_eq!(layout.blocks.len(), 7186);
    assert_eq!(color(&layout, [28, 39, 0]), None);
    assert_eq!(color(&layout, [28, 39, 21]), Some(STONE));
    assert_eq!(color(&layout, [28, 42, 21]), None);
    assert_eq!(color(&layout, [28, 43, 21]), Some(BRICK));
    for z in [5, 9, 13, 17] {
        assert_eq!(color(&layout, [26, 44, z]), Some(LIGHT));
        assert_eq!(color(&layout, [31, 44, z]), Some(LIGHT));
    }
    assert_eq!(color(&layout, [27, 59, 27]), Some(LIGHT));
    assert_eq!(color(&layout, [28, 60, 28]), None);
}

#[test]
fn room_designs_change_lamps_and_side_clearance() {
    for (design, lamp, corner, opening) in [
        (0, [1, 41, 1], STONE, Some(BRICK)),
        (1, [2, 41, 2], BRICK, None),
        (2, [3, 41, 3], DARK, Some(BRICK)),
    ] {
        let mut native = example("simple", 180, 16);
        native.monument.as_mut().unwrap().rooms[0].design = design;
        let layout = assemble(native).unwrap();
        assert_eq!(color(&layout, [0, 41, 0]), Some(corner));
        assert_eq!(color(&layout, [0, 42, 3]), opening);
        assert_eq!(color(&layout, [0, 40, 3]), None);
        assert_eq!(color(&layout, lamp), (design < 2).then_some(LIGHT));
    }
}

#[test]
fn the_raised_landing_is_present_only_below_an_upper_side_door() {
    let mut native = example("double_yz", 180, 6);
    native.monument.as_mut().unwrap().openings[27] = 16;
    let layout = assemble(native).unwrap();
    assert_eq!(color(&layout, [0, 44, 4]), None);
    assert_eq!(color(&layout, [1, 43, 4]), Some(BRICK));
    assert_eq!(color(&layout, [1, 40, 2]), Some(BRICK));
    assert_eq!(color(&layout, [6, 43, 4]), None);
    assert_eq!(color(&layout, [3, 41, 7]), Some(LIGHT));
    assert_eq!(color(&layout, [4, 45, 8]), Some(LIGHT));
}
