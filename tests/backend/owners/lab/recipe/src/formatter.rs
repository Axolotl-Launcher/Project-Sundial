// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_lab_minecraft::JavaVersionId;

fn version(name: &str) -> JavaVersionId {
    JavaVersionId::parse(name).expect("test version exists")
}

#[test]
fn formats_java_1_12_ingredients_and_results_with_legacy_data_values() {
    let formatter = JavaRecipeFormatter::for_version(version("1.12"));
    let stone = ItemRef::parse("minecraft:stone:1");
    assert_eq!(
        formatter.ingredient(&stone, false),
        serde_json::json!({"item": "minecraft:stone", "data": 1})
    );
    assert_eq!(
        formatter.result(&stone, Some(2)),
        serde_json::json!({"item": "minecraft:stone", "data": 1, "count": 2})
    );
    assert_eq!(formatter.type_name("crafting_shaped"), "crafting_shaped");
}

#[test]
fn formats_java_1_13_ingredients_tags_and_string_cooking_results() {
    let formatter = JavaRecipeFormatter::for_version(version("1.13"));
    let iron = ItemRef::parse("minecraft:iron_ingot");
    assert_eq!(
        formatter.ingredient(&iron, false),
        serde_json::json!({"item": "minecraft:iron_ingot"})
    );
    assert_eq!(
        formatter.ingredient(&iron, true),
        serde_json::json!({"tag": "minecraft:iron_ingot"})
    );
    assert_eq!(
        formatter.result(&iron, None),
        serde_json::json!({"item": "minecraft:iron_ingot"})
    );
    assert_eq!(
        formatter.cooking_result(&iron, None),
        serde_json::json!("minecraft:iron_ingot")
    );
    assert_eq!(formatter.type_name("smelting"), "smelting");
}

#[test]
fn namespaces_recipe_types_from_java_1_14_onwards() {
    let formatter = JavaRecipeFormatter::for_version(version("1.14"));
    assert_eq!(formatter.type_name("smelting"), "minecraft:smelting");
}

#[test]
fn keeps_item_results_through_java_1_20() {
    let formatter = JavaRecipeFormatter::for_version(version("1.20"));
    let iron = ItemRef::parse("minecraft:iron_ingot");
    assert_eq!(
        formatter.result(&iron, Some(3)),
        serde_json::json!({"item": "minecraft:iron_ingot", "count": 3})
    );
    assert_eq!(
        formatter.cooking_result(&iron, Some(2)),
        serde_json::json!("minecraft:iron_ingot")
    );
    let stonecutter = formatter.stonecutter_result(&iron, Some(4));
    assert_eq!(
        serde_json::Value::Object(stonecutter),
        serde_json::json!({"result": "minecraft:iron_ingot", "count": 4})
    );
}

#[test]
fn switches_results_to_id_objects_from_java_1_21() {
    let formatter = JavaRecipeFormatter::for_version(version("1.21"));
    let iron = ItemRef::parse("minecraft:iron_ingot");
    assert_eq!(
        formatter.result(&iron, Some(3)),
        serde_json::json!({"id": "minecraft:iron_ingot", "count": 3})
    );
    assert_eq!(
        formatter.cooking_result(&iron, None),
        serde_json::json!({"id": "minecraft:iron_ingot"})
    );
    let stonecutter = formatter.stonecutter_result(&iron, Some(4));
    assert_eq!(
        serde_json::Value::Object(stonecutter),
        serde_json::json!({"result": {"id": "minecraft:iron_ingot", "count": 4}})
    );
}

#[test]
fn uses_string_ingredients_and_tag_references_from_java_1_21_2() {
    let formatter = JavaRecipeFormatter::for_version(version("1.21.2"));
    let iron = ItemRef::parse("minecraft:iron_ingot");
    assert_eq!(
        formatter.ingredient(&iron, false),
        serde_json::json!("minecraft:iron_ingot")
    );
    assert_eq!(
        formatter.ingredient(&iron, true),
        serde_json::json!("#minecraft:iron_ingot")
    );
}
