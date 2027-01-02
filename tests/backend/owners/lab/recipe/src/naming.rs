// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::model::{NameMode, RecipeSlot, RecipeState, RecipeType, SlotValue};
use axlauncher_lab_minecraft::ItemInfo;
use std::collections::BTreeMap;

fn context() -> SlotContext {
    let names = [
        ("minecraft:iron_ingot", "Iron Ingot"),
        ("minecraft:beef", "Raw Beef"),
        ("minecraft:cooked_beef", "Steak"),
        ("minecraft:stone", "Stone"),
        ("minecraft:stone_bricks", "Stone Bricks"),
        ("minecraft:stick", "Stick"),
    ];
    let items = names.map(|(id, name)| ItemInfo {
        id: id.to_string(),
        name: name.to_string(),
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

fn recipe(recipe_type: RecipeType) -> RecipeState {
    RecipeState::new(recipe_type)
}

#[test]
fn sanitizes_recipe_file_names() {
    assert_eq!(sanitize_recipe_name("  Iron Bars!  "), "iron_bars");
    assert_eq!(sanitize_recipe_name("a__b---c"), "a_b_c");
}

#[test]
fn generates_automatic_names_for_every_recipe_type() {
    let ctx = context();
    let mut crafting = recipe(RecipeType::Crafting);
    crafting
        .slots
        .insert(RecipeSlot::CraftingResult, item("minecraft:iron_ingot"));
    assert_eq!(get_auto_recipe_name(&crafting, &ctx), "iron_ingot");

    let mut smelting = recipe(RecipeType::Smelting);
    smelting
        .slots
        .insert(RecipeSlot::CookingIngredient, item("minecraft:beef"));
    smelting
        .slots
        .insert(RecipeSlot::CookingResult, item("minecraft:cooked_beef"));
    assert_eq!(
        get_auto_recipe_name(&smelting, &ctx),
        "cooked_beef_from_smelting"
    );

    let mut stonecutter = recipe(RecipeType::Stonecutter);
    stonecutter
        .slots
        .insert(RecipeSlot::StonecutterIngredient, item("minecraft:stone"));
    stonecutter.slots.insert(
        RecipeSlot::StonecutterResult,
        item("minecraft:stone_bricks"),
    );
    assert_eq!(
        get_auto_recipe_name(&stonecutter, &ctx),
        "stone_bricks_from_stone_stonecutting"
    );
}

#[test]
fn assigns_unique_names_across_duplicate_auto_names() {
    let ctx = context();
    let mut first = recipe(RecipeType::Crafting);
    first
        .slots
        .insert(RecipeSlot::CraftingResult, item("minecraft:iron_ingot"));
    let mut second = recipe(RecipeType::Crafting);
    second
        .slots
        .insert(RecipeSlot::CraftingResult, item("minecraft:iron_ingot"));
    let names = resolve_recipe_names(&[first.clone(), second.clone()], &ctx);
    assert_eq!(names[&first.id].resolved_name, "iron_ingot");
    assert_eq!(names[&second.id].resolved_name, "iron_ingot_2");
}

#[test]
fn manual_names_are_preserved_and_empty_manual_names_fall_back_to_auto() {
    let ctx = context();
    let mut first = recipe(RecipeType::Crafting);
    first.name_mode = NameMode::Manual;
    first.name = "my_recipe".to_string();
    first
        .slots
        .insert(RecipeSlot::CraftingResult, item("minecraft:iron_ingot"));
    let mut second = recipe(RecipeType::Crafting);
    second.name_mode = NameMode::Manual;
    second
        .slots
        .insert(RecipeSlot::CraftingResult, item("minecraft:iron_ingot"));
    let names = resolve_recipe_names(&[first.clone(), second.clone()], &ctx);
    assert_eq!(names[&first.id].resolved_name, "my_recipe");
    assert_eq!(names[&second.id].resolved_name, "iron_ingot");
    assert_eq!(
        get_current_recipe_name(&second, &[first, second.clone()], &ctx).resolved_name,
        "iron_ingot"
    );
    assert_eq!(names[&second.id].sidebar_title, "Iron Ingot");
}

#[test]
fn duplicate_manual_names_receive_distinct_suffixes() {
    let ctx = context();
    let mut first = recipe(RecipeType::Crafting);
    first.name_mode = NameMode::Manual;
    first.name = "same".to_string();
    let mut second = recipe(RecipeType::Crafting);
    second.name_mode = NameMode::Manual;
    second.name = "same".to_string();
    let mut third = recipe(RecipeType::Crafting);
    third
        .slots
        .insert(RecipeSlot::CraftingResult, item("minecraft:iron_ingot"));
    let mut fourth = recipe(RecipeType::Crafting);
    fourth.name_mode = NameMode::Manual;
    fourth.name = "iron_ingot".to_string();
    let names = resolve_recipe_names(
        &[first.clone(), second.clone(), third.clone(), fourth.clone()],
        &ctx,
    );
    assert_eq!(names[&first.id].resolved_name, "same");
    assert_eq!(names[&second.id].resolved_name, "same_2");
    assert_eq!(names[&fourth.id].resolved_name, "iron_ingot");
    assert_eq!(names[&third.id].resolved_name, "iron_ingot_2");
}

#[test]
fn naming_keeps_legacy_data_suffix_and_strips_minecraft_namespace() {
    let ctx = context();
    let mut state = recipe(RecipeType::Crafting);
    state.slots.insert(
        RecipeSlot::CraftingResult,
        SlotValue::Item {
            extra: BTreeMap::new(),
            id: "minecraft:stone:1".to_string(),
            count: None,
        },
    );
    assert_eq!(get_auto_recipe_name(&state, &ctx), "stone_data_1");
}
