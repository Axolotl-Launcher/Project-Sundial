// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    Feature,
    structure::{ContainerKind, FixedItem},
};
use serde_json::json;

const TRAIL: Marker = Marker {
    kind: Feature::TrailRuins,
    at: [608, 32],
    ship: None,
};

fn container(id: u32) -> Container {
    Container {
        id,
        piece: id as usize,
        kind: ContainerKind::SuspiciousGravel,
        x: 0,
        y: Some(0),
        z: 0,
        table: Some("archaeology/trail_ruins_rare".into()),
        loot_seed: Some(u64::MAX.to_string()),
        estimated: true,
        fixed: Vec::new(),
    }
}

fn fixed(id: u32) -> Container {
    let mut c = container(id);
    c.fixed = vec![FixedItem {
        id: "minecraft:iron_axe".into(),
        count: 1,
        enchantments: vec![Enchantment {
            id: "minecraft:efficiency".into(),
            level: 1,
        }],
    }];
    c
}

#[test]
fn replies_stay_with_their_containers_even_with_fixed_and_missing_inputs() {
    let mut missing = container(2);
    missing.loot_seed = None;
    let containers = [container(0), fixed(1), missing, container(3)];
    let rolls = containers.iter().map(|c| plan(TRAIL, c)).collect();
    let reply = json!([
        {"supported":true,"truncated":true,"items":[{"id":"coal","count":1},{"id":"coal","count":3}]},
        {"supported":false,"unresolvedTables":["test"]},
    ]);
    let results = assemble(rolls, 2, Ok(reply));
    assert_eq!(results.len(), containers.len());
    let first = results[0].as_ref().unwrap();
    assert!(first.truncated && first.estimated && first.supported);
    assert_eq!(first.items.len(), 1);
    assert_eq!(first.items[0].count, 4);
    let axe = results[1].as_ref().unwrap();
    assert!(!axe.estimated);
    assert_eq!(axe.items[0].enchantments[0].level, 1);
    assert!(results[2].is_err());
    let last = results[3].as_ref().unwrap();
    assert!(!last.supported);
    assert_eq!(last.unresolved_tables, ["test"]);
}

#[test]
fn wrong_reply_length_and_transport_errors_leave_local_loot_usable() {
    let containers = [container(0), fixed(1), container(2)];
    for reply in [
        Ok(json!([{}])),
        Ok(json!([{}, {}, {}])),
        Err("stopped".into()),
    ] {
        let rolls = containers.iter().map(|c| plan(TRAIL, c)).collect();
        let results = assemble(rolls, 2, reply);
        assert!(results[0].is_err());
        assert_eq!(results[1], Ok(fixed_loot(&containers[1])));
        assert!(results[2].is_err());
    }
}

#[test]
fn preserves_the_full_unsigned_seed_and_rejects_invalid_or_unbounded_rows() {
    let mut c = container(0);
    let Roll::Named { seed, .. } = plan(TRAIL, &c) else {
        panic!("expected a named table")
    };
    assert_eq!(seed, "18446744073709551615");
    for value in ["-1", "+2", "3.5", "18446744073709551616", ""] {
        c.loot_seed = Some(value.into());
        assert!(matches!(plan(TRAIL, &c), Roll::Local(Err(_))));
    }
    c.loot_seed = Some("0".into());
    c.table = Some("x".repeat(257));
    assert!(matches!(plan(TRAIL, &c), Roll::Local(Err(_))));
}
