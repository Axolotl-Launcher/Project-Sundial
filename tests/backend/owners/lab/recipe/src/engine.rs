// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::context::SlotContext;
use crate::model::{CraftingOptions, RecipeSlot, RecipeState, RecipeType, SlotValue};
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
        extra: BTreeMap::new(),
        id: id.to_string(),
        count: None,
    }
}

fn slot_item_count(id: &str, count: u32) -> SlotValue {
    SlotValue::Item {
        extra: BTreeMap::new(),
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
        extra: BTreeMap::new(),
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
    let stable = generate_java_recipe(&state, version("1.20"), &context()).unwrap();
    assert_eq!(stable["result"], json!("minecraft:cooked_beef"));
    let modern = generate_java_recipe(&state, version("1.21"), &context()).unwrap();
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
    let stable = generate_java_recipe(&state, version("1.20"), &context()).unwrap();
    assert_eq!(stable["result"], json!("minecraft:stone_bricks"));
    assert_eq!(stable["count"], json!(2));
    let modern = generate_java_recipe(&state, version("1.21"), &context()).unwrap();
    assert_eq!(
        modern["result"],
        json!({"id": "minecraft:stone_bricks", "count": 2})
    );
}

#[test]
fn gates_legacy_and_modern_smithing_recipe_types_at_java_1_20() {
    let legacy = RecipeType::Smithing;
    let trim = RecipeType::SmithingTrim;
    let transform = RecipeType::SmithingTransform;
    assert!(is_recipe_type_available(version("1.19"), legacy));
    assert!(!is_recipe_type_available(version("1.20"), legacy));
    assert!(!is_recipe_type_available(version("1.19"), trim));
    assert!(is_recipe_type_available(version("1.20"), trim));
    assert!(!is_recipe_type_available(version("1.19"), transform));
    assert!(is_recipe_type_available(version("1.20"), transform));

    let mut legacy_recipe = recipe(RecipeType::Smithing);
    for (slot, id) in [
        (RecipeSlot::SmithingBase, "minecraft:iron_bars"),
        (RecipeSlot::SmithingAddition, "minecraft:diamond"),
        (RecipeSlot::SmithingResult, "minecraft:diamond_sword"),
    ] {
        put(&mut legacy_recipe, slot, slot_item(id));
    }
    assert_eq!(
        generate_java_recipe(&legacy_recipe, version("1.19"), &context()).unwrap()["type"],
        json!("minecraft:smithing")
    );
    assert!(matches!(
        generate_java_recipe(&legacy_recipe, version("1.20"), &context()),
        Err(RecipeError::UnsupportedType)
    ));
}

#[test]
fn generates_modern_smithing_transform_only_from_java_1_20() {
    let mut transform_recipe = recipe(RecipeType::SmithingTransform);
    for (slot, id) in [
        (RecipeSlot::SmithingTemplate, "minecraft:iron_bars"),
        (RecipeSlot::SmithingBase, "minecraft:diamond_sword"),
        (RecipeSlot::SmithingAddition, "minecraft:diamond"),
        (RecipeSlot::SmithingResult, "minecraft:diamond_sword"),
    ] {
        put(&mut transform_recipe, slot, slot_item(id));
    }
    assert!(matches!(
        generate_java_recipe(&transform_recipe, version("1.19"), &context()),
        Err(RecipeError::UnsupportedType)
    ));
    assert_eq!(
        generate_java_recipe(&transform_recipe, version("1.20"), &context()).unwrap()["type"],
        json!("minecraft:smithing_transform")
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
    let transform_output = generate_java_recipe(&transform, version("1.20"), &context()).unwrap();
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
    let one_nineteen = generate_java_recipe(&shaped, version("1.19"), &context()).unwrap();
    assert!(one_nineteen.get("category").is_none());
    assert!(one_nineteen.get("show_notification").is_none());
    let new = generate_java_recipe(&shaped, version("1.20"), &context()).unwrap();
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
