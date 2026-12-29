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
    assert!(!solid([3, 41, 7]));
    assert!(!solid([3, 41, 8]));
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
}
