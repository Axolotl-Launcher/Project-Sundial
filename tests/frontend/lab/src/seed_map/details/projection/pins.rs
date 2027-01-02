// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::render;
use super::*;
use crate::seed_map::details::tests::trial;
use serde_json::json;

fn gravel() -> Layout {
    let mut layout = trial();
    layout.insight = serde_json::from_value(json!({
        "pieces": [],
        "containers": [
            {"id": 20, "piece": 0, "type": "suspicious_gravel", "x":3,"y":0,"z":-2, "table":"archaeology/trail_ruins_common"},
            {"id": 90, "piece": 1, "type": "suspicious_gravel", "x":3,"y":4,"z":-2, "table":"archaeology/trail_ruins_rare"}
        ]
    })).unwrap();
    layout
}

#[test]
fn locating_an_inventory_preserves_user_zoom_and_both_view_angles() {
    let layout = gravel();
    for plan in [true, false] {
        let original = Orbit {
            pins: Pins::Rare,
            yaw: -1.42,
            pitch: 0.24,
            plan,
            focus: Some(0),
            cut: Some(1),
            zoom: 2.65,
            pan: [15., 4., -8.],
            ..Orbit::default()
        };
        let (orbit, piece) = locate_container(&layout, original, 90).unwrap();
        assert_eq!(piece, 1);
        assert_eq!(orbit.focus, None);
        assert_eq!(orbit.cut, None);
        assert_eq!(orbit.pins, Pins::Rare);
        assert_eq!(orbit.plan, plan);
        assert_eq!(orbit.yaw, original.yaw);
        assert_eq!(orbit.pitch, original.pitch);
        assert_eq!(orbit.zoom, original.zoom);
        let center = Projection::new(&layout, orbit).center;
        assert_eq!(center, [3.5, 4.5, -1.5]);
        let frame = render(&layout, orbit);
        let hit = pin_at(&frame.hits, [320., 240.]).unwrap();
        assert_eq!(hit.target, Target::Container(90));
        assert!(hit.selected);
        assert!(locate_container(&layout, original, 100).is_none());
    }
}

#[test]
fn matching_room_and_slice_survive_locating_a_common_block() {
    let layout = gravel();
    let original = Orbit {
        pins: Pins::Rare,
        focus: Some(0),
        cut: Some(1),
        ..Orbit::default()
    };
    let (orbit, piece) = locate_container(&layout, original, 20).unwrap();
    assert_eq!(piece, 0);
    assert_eq!(orbit.focus, Some(0));
    assert_eq!(orbit.cut, Some(1));
    assert_eq!(orbit.pins, Pins::Containers);
}

#[test]
fn a_selected_common_find_stays_above_rare_gravel_in_the_same_column() {
    let layout = gravel();
    let original = Orbit {
        plan: true,
        pins: Pins::Off,
        ..Orbit::default()
    };
    let (orbit, _) = locate_container(&layout, original, 20).unwrap();
    let frame = render(&layout, orbit);
    assert_eq!(frame.hits.len(), 2);
    for at in [[320., 240.], [329., 249.]] {
        let selected = pin_at(&frame.hits, at).unwrap();
        assert_eq!(selected.target, Target::Container(20));
        assert_eq!(selected.color, CONTAINER_COLOR);
    }
    assert!(pin_at(&frame.hits, [340., 240.]).is_none());
}
