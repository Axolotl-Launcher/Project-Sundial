// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[path = "jigsaw/colors.rs"]
mod colors;
#[path = "jigsaw/sources.rs"]
mod sources;

#[test]
fn every_snapshot_has_complete_runs_and_a_valid_palette() {
    let pack = pack().unwrap();
    for (name, versions) in &pack.templates {
        assert!(!versions.is_empty(), "{name}");
        assert!(
            versions
                .windows(2)
                .all(|pair| pair[0].since < pair[1].since),
            "{name}"
        );
        for snapshot in versions {
            let volume = snapshot.size.iter().product::<i32>();
            let count: u32 = snapshot.runs.iter().map(|(n, _)| n).sum();
            assert_eq!(count, u32::try_from(volume).unwrap(), "{name}");
            assert!(
                snapshot
                    .runs
                    .iter()
                    .all(|&(n, index)| n > 0 && usize::from(index) < pack.colors.len() + 2),
                "{name}"
            );
        }
    }
}

#[test]
fn features_keep_indices_and_missing_models_keep_bounds() {
    let names = ["feature/oak", "bastion/blocks/gold", "bastion/future_piece"];
    let pieces = names
        .into_iter()
        .enumerate()
        .map(|(id, name)| {
            serde_json::json!({
                "id": id, "name": name, "position": [id, 64, 1], "rotation": 90,
                "min": [id,64,1], "max": [id,64,1]
            })
        })
        .collect::<Vec<_>>();
    let native = serde_json::from_value(serde_json::json!({"pieces":pieces})).unwrap();
    let layout = assemble(native, 12111).unwrap();
    assert!(layout.partial);
    assert_eq!(layout.parts.len(), 3);
    assert_eq!(layout.blocks.len(), 1);
    assert_eq!(layout.blocks[0].part, 1);
    assert_eq!(layout.blocks[0].at, [1, 64, 1]);
}

#[test]
fn mansion_mirrors_are_applied_before_rotation() {
    for (mirror, expected) in [(0, [13, 65, 22]), (1, [7, 65, 22]), (2, [13, 65, 18])] {
        let piece = serde_json::from_value(serde_json::json!({
            "name":"woodland_mansion/1x2_a1", "mirror":mirror,
            "position":[10,64,20], "rotation":90,
        }))
        .unwrap();
        assert_eq!(transform(&piece, [2, 1, -3]), expected);
    }
}

#[test]
fn hidden_outpost_plates_do_not_shift_tower_or_cage_ids() {
    let pieces = ["base_plate", "watchtower", "feature_plate", "feature_cage1"]
        .into_iter()
        .enumerate()
        .map(|(id, name)| {
            let x = 20 * id;
            serde_json::json!({
                "id": id, "name": format!("pillager_outpost/{name}"),
                "position":[x,64,0], "rotation":0,
                "min":[x,64,0],"max":[x+14,86,14], "overgrowth":[0,15,225]
            })
        })
        .collect::<Vec<_>>();
    let native: Native = serde_json::from_value(serde_json::json!({"pieces":pieces})).unwrap();
    assert!(overgrown(&native.pieces[1], [20, 65, 0]));
    assert!(overgrown(&native.pieces[1], [20, 64, 1]));
    assert!(!overgrown(&native.pieces[1], [21, 64, 0]));
    let layout = assemble(native, 260400).unwrap();
    assert!(!layout.partial);
    assert_eq!(
        layout.insight.pieces().map(|p| p.id).collect::<Vec<_>>(),
        [1, 3]
    );
    assert!(layout.parts[0].is_guide());
    assert!(layout.parts[2].is_guide());
    assert!(layout.blocks.iter().all(|b| b.part == 1 || b.part == 3));
    assert!(layout.blocks.iter().any(|b| b.part == 3));
}
