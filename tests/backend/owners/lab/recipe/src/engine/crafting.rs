// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::model::{RecipeSlot, SlotValue};
use axlauncher_lab_minecraft::ItemInfo;
use std::collections::BTreeMap;

fn context() -> SlotContext {
    let items = [
        "minecraft:iron_ingot",
        "minecraft:stick",
        "minecraft:oak_planks",
        "minecraft:diamond",
        "minecraft:oak_slab",
    ]
    .map(|id| ItemInfo {
        id: id.to_string(),
        name: id.to_string(),
        texture: None,
    });
    SlotContext::from_parts(items, BTreeMap::new(), &[], &[])
}

fn item(id: &str) -> SlotValue {
    SlotValue::Item {
        extra: BTreeMap::new(),
        id: id.to_string(),
        count: None,
    }
}

fn grid(entries: &[(usize, &str)]) -> Vec<Option<SlotValue>> {
    let mut cells = vec![None; 9];
    for (index, id) in entries {
        cells[*index] = Some(item(id));
    }
    cells
}

#[test]
fn assigns_the_most_common_ingredient_to_hash() {
    let ctx = context();
    let cells = grid(&[
        (0, "minecraft:iron_ingot"),
        (1, "minecraft:iron_ingot"),
        (3, "minecraft:stick"),
    ]);
    let (keys, reverse) = assign_crafting_keys(&cells, &ctx).unwrap();
    assert_eq!(reverse.get("minecraft:iron_ingot"), Some(&'#'));
    assert_eq!(reverse.get("minecraft:stick"), Some(&'/'));
    assert_eq!(keys.len(), 2);
}

#[test]
fn trims_empty_rows_and_columns_unless_positions_are_kept() {
    let ctx = context();
    let cells = grid(&[(4, "minecraft:diamond")]);
    let (_, reverse) = assign_crafting_keys(&cells, &ctx).unwrap();
    assert_eq!(build_pattern(&cells, &reverse, &ctx, false), vec!["#"]);
    assert_eq!(
        build_pattern(&cells, &reverse, &ctx, true),
        vec!["   ", " # ", "   "]
    );
}

#[test]
fn custom_missing_references_fall_back_to_their_uid_for_patterns() {
    let ctx = context();
    let cells = vec![
        None,
        None,
        None,
        None,
        Some(SlotValue::CustomItem {
            extra: BTreeMap::new(),
            uid: "ghost".to_string(),
            count: None,
        }),
        None,
        None,
        None,
        None,
    ];
    let (keys, reverse) = assign_crafting_keys(&cells, &ctx).unwrap();
    assert_eq!(reverse.get("custom_item:ghost"), Some(&'#'));
    assert_eq!(keys.len(), 1);
    assert_eq!(build_pattern(&cells, &reverse, &ctx, false), vec!["#"]);
}

#[test]
fn ties_keep_the_first_ingredient_as_hash_and_name_others() {
    let ctx = context();
    let cells: Vec<Option<SlotValue>> = (0..9)
        .map(|index| {
            Some(item(if index % 2 == 0 {
                "minecraft:iron_ingot"
            } else {
                "minecraft:stick"
            }))
        })
        .collect();
    let (keys, reverse) = assign_crafting_keys(&cells, &ctx).unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(reverse.get("minecraft:iron_ingot"), Some(&'#'));
    assert_eq!(reverse.get("minecraft:stick"), Some(&'/'));
    let rows = build_pattern(&cells, &reverse, &ctx, false);
    assert_eq!(rows, vec!["#/#", "/#/", "#/#"]);
}

#[test]
fn tags_and_items_with_the_same_path_keep_distinct_keys() {
    let items = [ItemInfo {
        id: "minecraft:stone".to_string(),
        name: "Stone".to_string(),
        texture: None,
    }];
    let ctx = SlotContext::from_parts(items, BTreeMap::new(), &[], &[]);
    let tag = SlotValue::VanillaTag {
        extra: BTreeMap::new(),
        id: "minecraft:stone".to_string(),
    };
    let cells = vec![
        Some(item("minecraft:stone")),
        Some(tag),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    ];
    let (keys, reverse) = assign_crafting_keys(&cells, &ctx).unwrap();
    assert_eq!(keys.len(), 2);
    assert!(reverse.contains_key("minecraft:stone"));
    assert!(reverse.contains_key("#minecraft:stone"));
    assert_eq!(build_pattern(&cells, &reverse, &ctx, false), vec!["#S"]);
}

#[test]
fn crafting_recipe_uses_two_by_two_disabled_cells() {
    let mut state = crate::model::RecipeState::new(crate::model::RecipeType::Crafting);
    state.crafting.two_by_two = true;
    state
        .slots
        .insert(RecipeSlot::Crafting3, item("minecraft:stick"));
    let values = grid_values(&state);
    assert!(values[2].is_none());
    assert!(values[0].is_none());
}
