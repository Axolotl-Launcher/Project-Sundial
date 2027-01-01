// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::seed_map::Feature;
use serde_json::json;

const AREA: Rect = [[0, 0], [31, 31]];

fn portal(at: [i32; 2]) -> Marker {
    Marker {
        kind: Feature::RuinedPortal,
        at,
        ship: None,
    }
}

fn partial() -> Read {
    let insight = serde_json::from_value(json!({
        "supported": true, "pieces": [], "limits": ["partial_layout"]
    }))
    .unwrap();
    Read {
        insight,
        loot: Vec::new(),
    }
}

#[test]
fn an_unrelated_portal_in_the_discovery_margin_does_not_truncate_a_search() {
    let mut tally = Tally::default();
    let outside = portal([-128, 192]);
    let mut read = partial();
    tally.record_layout(AREA, outside, &read);
    assert!(!tally.partial_layout && !tally.truncated);
    read.insight.truncated = true;
    tally.record_layout(AREA, outside, &read);
    assert!(tally.truncated);
}

#[test]
fn report_partial_starts_and_containers_crossing_the_selection_edge() {
    let mut tally = Tally::default();
    let mut read = partial();
    tally.record_layout(AREA, portal([0, 31]), &read);
    assert!(tally.partial_layout && !tally.truncated);
    let chest = serde_json::from_value(json!({
        "id": 10, "piece": 0, "x": 0, "y": 61, "z": 28
    }))
    .unwrap();
    read.loot.push((chest, Ok(Loot::default())));
    let mut crossing = Tally::default();
    crossing.record_layout(AREA, portal([-4, 32]), &read);
    assert!(crossing.partial_layout && !crossing.truncated);
}
