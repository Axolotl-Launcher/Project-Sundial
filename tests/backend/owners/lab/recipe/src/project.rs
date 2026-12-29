// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::model::{CustomItem, RecipeSlot, RecipeType, SlotValue};
use crate::versions::default_cooking_time;
use axlauncher_lab_minecraft::JavaVersionId;
use serde_json::json;

fn version(name: &str) -> JavaVersionId {
    JavaVersionId::parse(name).expect("test version exists")
}

#[test]
fn v1_projects_migrate_without_changing_version_recipes_or_custom_resources() {
    let custom = CustomItem {
        uid: "custom".to_string(),
        id: "custom:item".to_string(),
        name: "My item".to_string(),
        texture: "data:image/png;base64,AA".to_string(),
        created_at: "2026-10-17".to_string(),
    };
    let mut old = RecipeProject {
        selected_version: "26.2".to_string(),
        custom_items: vec![custom.clone()],
        ..RecipeProject::default()
    };
    old.recipes[0].cooking.time = Some(73);
    let mut value = serde_json::to_value(&old).unwrap();
    value["version"] = json!(1);
    let migrated = migrate_recipe_project(&value);
    assert_eq!(migrated.version, 2);
    assert_eq!(migrated.selected_version, "26.2");
    assert_eq!(migrated.recipes[0].cooking.time, Some(73));
    assert_eq!(migrated.custom_items, vec![custom]);
}

#[test]
fn invalid_recipe_entries_are_dropped_and_missing_selection_is_repaired() {
    let value = json!({
        "version": 2,
        "selectedVersion": "not-a-version",
        "selectedRecipeId": "missing",
        "recipes": [
            {"id": "keep", "recipeType": "smelting"},
            {"id": "drop", "recipeType": "unknown"},
            "not-an-object"
        ]
    });
    let migrated = migrate_recipe_project(&value);
    assert_eq!(migrated.recipes.len(), 1);
    assert_eq!(migrated.recipes[0].id, "keep");
    assert_eq!(migrated.selected_recipe_id, "keep");
    assert_eq!(
        migrated.selected_version,
        axlauncher_lab_minecraft::LATEST_JAVA_VERSION.as_str()
    );
}

#[test]
fn version_switching_preserves_brewing_fields_and_actual_processing_ticks() {
    let mut blast = RecipeState::new(RecipeType::Blasting);
    blast.cooking.time = Some(101);
    let mut brew = RecipeState::new(RecipeType::Brewing);
    brew.brewing.as_mut().unwrap().output_potion = "minecraft:strength".to_string();
    let mut project = RecipeProject {
        selected_version: "26.2".to_string(),
        recipes: vec![blast, brew],
        ..RecipeProject::default()
    };
    switch_project_version(&mut project, version("26.3"));
    assert_eq!(project.recipes[0].cooking.time, Some(202));
    assert_eq!(
        default_cooking_time(RecipeType::Blasting, version("26.3")),
        200
    );
    assert_eq!(
        default_cooking_time(RecipeType::Smoking, version("26.2")),
        100
    );
    project.recipes[0].cooking.time = Some(201);
    switch_project_version(&mut project, version("26.2"));
    assert_eq!(project.recipes[0].cooking.time, Some(101));
    assert_eq!(project.recipes[1].recipe_type, RecipeType::Brewing);
    assert_eq!(
        project.recipes[1].brewing.as_ref().unwrap().output_potion,
        "minecraft:strength"
    );
    assert_eq!(
        default_cooking_time(RecipeType::Smelting, version("26.3")),
        200
    );
    assert_eq!(
        default_cooking_time(RecipeType::CampfireCooking, version("26.3")),
        100
    );
}

#[test]
fn project_round_trips_through_json_text() {
    let mut project = RecipeProject::default();
    project.recipes[0].slots.insert(
        RecipeSlot::CraftingResult,
        SlotValue::Item {
            id: "minecraft:stick".to_string(),
            count: Some(4),
        },
    );
    let text = serialize_recipe_project(&project).unwrap();
    let parsed = parse_recipe_project(text.as_bytes());
    assert_eq!(parsed, project);
}
