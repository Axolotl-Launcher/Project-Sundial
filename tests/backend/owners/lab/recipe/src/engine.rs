// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::context::SlotContext;
use crate::model::{
    BrewingState, CraftingOptions, CustomItem, CustomTag, RecipeSlot, RecipeState, RecipeType,
    SlotValue,
};
use crate::validation::{RecipeIssueCode, validate_recipe};
use axlauncher_lab_minecraft::{ItemInfo, JavaVersionId};
use serde_json::json;
use std::collections::BTreeMap;

fn version(name: &str) -> JavaVersionId {
    JavaVersionId::parse(name).expect("test version exists")
}

fn item(id: &str, texture: &str) -> ItemInfo {
    ItemInfo {
        id: id.to_string(),
        name: id.to_string(),
        texture: Some(texture.to_string()),
    }
}

fn context() -> SlotContext {
    let items = [
        item("minecraft:iron_ingot", "iron.png"),
        item("minecraft:stick", "stick.png"),
        item("minecraft:stone", "stone.png"),
        item("minecraft:stone_bricks", "bricks.png"),
        item("minecraft:diamond", "diamond.png"),
        item("minecraft:diamond_sword", "sword.png"),
        item("minecraft:iron_bars", "bars.png"),
        item("minecraft:oak_planks", "planks.png"),
        item("minecraft:beef", "beef.png"),
        item("minecraft:cooked_beef", "steak.png"),
    ];
    let mut tags = BTreeMap::new();
    tags.insert(
        "minecraft:planks".to_string(),
        vec!["minecraft:oak_planks".to_string()],
    );
    SlotContext::from_parts(items, tags, &[], &[])
}

fn slot_item(id: &str) -> SlotValue {
    SlotValue::Item {
        id: id.to_string(),
        count: None,
    }
}

fn slot_item_count(id: &str, count: u32) -> SlotValue {
    SlotValue::Item {
        id: id.to_string(),
        count: Some(count),
    }
}

fn recipe(recipe_type: RecipeType) -> RecipeState {
    let mut state = RecipeState::new(recipe_type);
    state.id = "recipe-1".to_string();
    state
}

fn put(state: &mut RecipeState, slot: RecipeSlot, value: SlotValue) {
    state.slots.insert(slot, value);
}

#[test]
fn builds_shaped_crafting_patterns_and_keys() {
    let mut state = recipe(RecipeType::Crafting);
    put(
        &mut state,
        RecipeSlot::Crafting1,
        slot_item("minecraft:iron_ingot"),
    );
    put(
        &mut state,
        RecipeSlot::Crafting2,
        slot_item("minecraft:iron_ingot"),
    );
    put(
        &mut state,
        RecipeSlot::Crafting3,
        slot_item("minecraft:iron_ingot"),
    );
    put(
        &mut state,
        RecipeSlot::Crafting4,
        slot_item("minecraft:stick"),
    );
    put(
        &mut state,
        RecipeSlot::CraftingResult,
        slot_item_count("minecraft:iron_bars", 16),
    );
    let output = generate_java_recipe(&state, version("1.21.2"), &context()).unwrap();
    assert_eq!(output["pattern"], json!(["###", "/  "]));
    assert_eq!(
        output["key"],
        json!({"#": "minecraft:iron_ingot", "/": "minecraft:stick"})
    );
    assert_eq!(
        output["result"],
        json!({"id": "minecraft:iron_bars", "count": 16})
    );
    assert_eq!(output["type"], json!("minecraft:crafting_shaped"));
}

#[test]
fn builds_shapeless_crafting_with_tag_ingredients() {
    let mut state = recipe(RecipeType::Crafting);
    state.crafting = CraftingOptions {
        shapeless: true,
        ..CraftingOptions::default()
    };
    let tag = SlotValue::VanillaTag {
        id: "minecraft:planks".to_string(),
    };
    put(&mut state, RecipeSlot::Crafting1, tag.clone());
    put(&mut state, RecipeSlot::Crafting2, tag);
    put(
        &mut state,
        RecipeSlot::CraftingResult,
        slot_item("minecraft:stick"),
    );
    let output = generate_java_recipe(&state, version("1.21.2"), &context()).unwrap();
    assert_eq!(
        output["ingredients"],
        json!(["#minecraft:planks", "#minecraft:planks"])
    );
    assert_eq!(output["type"], json!("minecraft:crafting_shapeless"));
}

#[test]
fn two_by_two_crafting_only_keeps_the_grid() {
    let mut state = recipe(RecipeType::Crafting);
    state.crafting.two_by_two = true;
    for slot in [
        RecipeSlot::Crafting1,
        RecipeSlot::Crafting2,
        RecipeSlot::Crafting4,
        RecipeSlot::Crafting5,
    ] {
        put(&mut state, slot, slot_item("minecraft:oak_planks"));
    }
    put(
        &mut state,
        RecipeSlot::CraftingResult,
        slot_item_count("minecraft:oak_planks", 4),
    );
    let output = generate_java_recipe(&state, version("1.21"), &context()).unwrap();
    assert_eq!(output["pattern"], json!(["##", "##"]));
}

#[test]
fn formats_smelting_across_version_boundaries() {
    let mut state = recipe(RecipeType::Smelting);
    put(
        &mut state,
        RecipeSlot::CookingIngredient,
        slot_item("minecraft:beef"),
    );
    put(
        &mut state,
        RecipeSlot::CookingResult,
        slot_item("minecraft:cooked_beef"),
    );
    state.cooking.experience = 0.35;
    let legacy = generate_java_recipe(&state, version("1.14"), &context()).unwrap();
    assert_eq!(legacy["type"], json!("minecraft:smelting"));
    assert_eq!(legacy["cookingtime"], json!(200));
    assert_eq!(legacy["result"], json!("minecraft:cooked_beef"));
    let modern = generate_java_recipe(&state, version("1.20"), &context()).unwrap();
    assert_eq!(modern["result"], json!({"id": "minecraft:cooked_beef"}));
}

#[test]
fn formats_stonecutting_result_and_count() {
    let mut state = recipe(RecipeType::Stonecutter);
    put(
        &mut state,
        RecipeSlot::StonecutterIngredient,
        slot_item("minecraft:stone"),
    );
    put(
        &mut state,
        RecipeSlot::StonecutterResult,
        slot_item_count("minecraft:stone_bricks", 2),
    );
    let legacy = generate_java_recipe(&state, version("1.14"), &context()).unwrap();
    assert_eq!(legacy["result"], json!("minecraft:stone_bricks"));
    assert_eq!(legacy["count"], json!(2));
    let modern = generate_java_recipe(&state, version("1.20"), &context()).unwrap();
    assert_eq!(
        modern["result"],
        json!({"id": "minecraft:stone_bricks", "count": 2})
    );
}

#[test]
fn formats_legacy_smithing_recipe() {
    let mut smithing = recipe(RecipeType::Smithing);
    put(
        &mut smithing,
        RecipeSlot::SmithingBase,
        slot_item("minecraft:iron_bars"),
    );
    put(
        &mut smithing,
        RecipeSlot::SmithingAddition,
        slot_item("minecraft:diamond"),
    );
    put(
        &mut smithing,
        RecipeSlot::SmithingResult,
        slot_item("minecraft:diamond_sword"),
    );
    let legacy = generate_java_recipe(&smithing, version("1.16"), &context()).unwrap();
    assert_eq!(legacy["type"], json!("minecraft:smithing"));
    assert_eq!(legacy["base"], json!({"item": "minecraft:iron_bars"}));
    assert_eq!(legacy["result"], json!({"item": "minecraft:diamond_sword"}));
}

#[test]
fn formats_trim_and_transform_smithing_recipes() {
    let mut trim = recipe(RecipeType::SmithingTrim);
    trim.smithing.trim_pattern = "minecraft:coast".to_string();
    put(
        &mut trim,
        RecipeSlot::SmithingTemplate,
        slot_item("minecraft:iron_bars"),
    );
    put(
        &mut trim,
        RecipeSlot::SmithingBase,
        slot_item("minecraft:diamond_sword"),
    );
    put(
        &mut trim,
        RecipeSlot::SmithingAddition,
        slot_item("minecraft:diamond"),
    );
    let trim_output = generate_java_recipe(&trim, version("1.21.5"), &context()).unwrap();
    assert_eq!(trim_output["type"], json!("minecraft:smithing_trim"));
    assert_eq!(trim_output["pattern"], json!("minecraft:coast"));

    let mut transform = recipe(RecipeType::SmithingTransform);
    put(
        &mut transform,
        RecipeSlot::SmithingTemplate,
        slot_item("minecraft:iron_bars"),
    );
    put(
        &mut transform,
        RecipeSlot::SmithingBase,
        slot_item("minecraft:diamond_sword"),
    );
    put(
        &mut transform,
        RecipeSlot::SmithingAddition,
        slot_item("minecraft:diamond"),
    );
    put(
        &mut transform,
        RecipeSlot::SmithingResult,
        slot_item("minecraft:diamond_sword"),
    );
    let transform_output = generate_java_recipe(&transform, version("1.19"), &context()).unwrap();
    assert_eq!(
        transform_output["type"],
        json!("minecraft:smithing_transform")
    );
    assert_eq!(
        transform_output["template"],
        json!({"item": "minecraft:iron_bars"})
    );
}

#[test]
fn gates_category_notification_and_stonecutter_group_by_version() {
    let mut shaped = recipe(RecipeType::Crafting);
    shaped.category = "building".to_string();
    shaped.show_notification = false;
    put(
        &mut shaped,
        RecipeSlot::Crafting1,
        slot_item("minecraft:oak_planks"),
    );
    put(
        &mut shaped,
        RecipeSlot::CraftingResult,
        slot_item("minecraft:stick"),
    );
    let old = generate_java_recipe(&shaped, version("1.18"), &context()).unwrap();
    assert!(old.get("category").is_none());
    assert!(old.get("show_notification").is_none());
    let new = generate_java_recipe(&shaped, version("1.19"), &context()).unwrap();
    assert_eq!(new["category"], json!("building"));
    assert_eq!(new["show_notification"], json!(false));

    let mut stonecutter = recipe(RecipeType::Stonecutter);
    stonecutter.group = "stone".to_string();
    put(
        &mut stonecutter,
        RecipeSlot::StonecutterIngredient,
        slot_item("minecraft:stone"),
    );
    put(
        &mut stonecutter,
        RecipeSlot::StonecutterResult,
        slot_item("minecraft:stone_bricks"),
    );
    assert_eq!(
        generate_java_recipe(&stonecutter, version("1.20"), &context()).unwrap()["group"],
        json!("stone")
    );
    assert!(
        generate_java_recipe(&stonecutter, version("26.1"), &context())
            .unwrap()
            .get("group")
            .is_none()
    );
}

fn brewing_state() -> RecipeState {
    let mut state = recipe(RecipeType::Brewing);
    put(
        &mut state,
        RecipeSlot::BrewingInput,
        slot_item("minecraft:potion"),
    );
    put(
        &mut state,
        RecipeSlot::BrewingReagent,
        slot_item("minecraft:nether_wart"),
    );
    put(
        &mut state,
        RecipeSlot::BrewingResult,
        slot_item("minecraft:potion"),
    );
    state.brewing = Some(BrewingState {
        input_potion: "minecraft:water".to_string(),
        output_potion: "minecraft:awkward".to_string(),
        ..BrewingState::default()
    });
    state
}

#[test]
fn brewing_matches_vanilla_26_3_shapes_and_requires_26_3() {
    let state = brewing_state();
    let output = generate_java_recipe(&state, version("26.3"), &context()).unwrap();
    assert_eq!(
        output,
        json!({
            "type": "minecraft:brewing",
            "input": {"item": "minecraft:potion", "potion_contents": {"potions": "minecraft:water"}},
            "reagent": {"item": "minecraft:nether_wart"},
            "output": {
                "id": "minecraft:potion",
                "components": {"minecraft:potion_contents": {"potion": "minecraft:awkward"}}
            }
        })
    );
    let ctx = context();
    assert!(validate_recipe(&state, version("26.3"), &ctx).is_empty());
    assert!(generate_java_recipe(&state, version("26.2"), &context()).is_err());
    assert!(
        validate_recipe(&state, version("26.2"), &ctx)
            .iter()
            .any(|issue| issue.code == RecipeIssueCode::UnsupportedType)
    );
}

#[test]
fn brewing_supports_counts_predicates_components_and_rejects_bad_json() {
    let mut state = recipe(RecipeType::Brewing);
    put(
        &mut state,
        RecipeSlot::BrewingInput,
        slot_item("minecraft:bucket"),
    );
    put(
        &mut state,
        RecipeSlot::BrewingReagent,
        slot_item("minecraft:potent_sulfur"),
    );
    put(
        &mut state,
        RecipeSlot::BrewingResult,
        slot_item_count("minecraft:sulfur_cube_bucket", 2),
    );
    state.brewing = Some(BrewingState {
        reagent_predicate: r#"{"components":{"minecraft:custom_data":{"quality":1}}}"#.to_string(),
        output_components: r#"{"minecraft:custom_name":"Custom bucket"}"#.to_string(),
        ..BrewingState::default()
    });
    let output = generate_java_recipe(&state, version("26.3"), &context()).unwrap();
    assert_eq!(
        output["output"],
        json!({
            "id": "minecraft:sulfur_cube_bucket",
            "count": 2,
            "components": {"minecraft:custom_name": "Custom bucket"}
        })
    );
    assert_eq!(
        output["reagent"],
        json!({"item": "minecraft:potent_sulfur", "components": {"minecraft:custom_data": {"quality": 1}}})
    );
    let ctx = context();
    for invalid in ["{", "[]", "null", "\"value\""] {
        state.brewing.as_mut().unwrap().output_components = invalid.to_string();
        assert!(
            validate_recipe(&state, version("26.3"), &ctx)
                .iter()
                .any(|issue| issue.code == RecipeIssueCode::InvalidBrewingJson)
        );
        assert!(generate_java_recipe(&state, version("26.3"), &ctx).is_err());
    }
}

#[test]
fn custom_items_and_tags_resolve_through_the_context() {
    let custom_items = vec![CustomItem {
        uid: "uid-1".to_string(),
        id: "custom:gem".to_string(),
        name: "Gem".to_string(),
        texture: String::new(),
        created_at: String::new(),
    }];
    let custom_tags = vec![CustomTag {
        uid: "uid-2".to_string(),
        id: "custom:gems".to_string(),
        values: vec![],
    }];
    let ctx = SlotContext::from_parts([], BTreeMap::new(), &custom_items, &custom_tags);
    let mut state = recipe(RecipeType::Crafting);
    state.crafting.shapeless = true;
    put(
        &mut state,
        RecipeSlot::Crafting1,
        SlotValue::CustomItem {
            uid: "uid-1".to_string(),
            count: None,
        },
    );
    put(
        &mut state,
        RecipeSlot::Crafting2,
        SlotValue::CustomTag {
            uid: "uid-2".to_string(),
        },
    );
    put(
        &mut state,
        RecipeSlot::CraftingResult,
        SlotValue::CustomItem {
            uid: "uid-1".to_string(),
            count: None,
        },
    );
    let output = generate_java_recipe(&state, version("1.21.2"), &ctx).unwrap();
    assert_eq!(output["ingredients"], json!(["custom:gem", "#custom:gems"]));
    assert_eq!(output["result"], json!({"id": "custom:gem"}));
}
