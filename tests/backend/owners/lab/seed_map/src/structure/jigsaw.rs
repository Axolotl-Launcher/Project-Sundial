// SPDX-FileCopyrightText: 2026 Axolotl Team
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
