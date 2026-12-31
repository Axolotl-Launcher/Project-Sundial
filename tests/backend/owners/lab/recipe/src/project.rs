// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::model::{RecipeSlot, RecipeState, RecipeType, SlotValue};
use crate::versions::default_cooking_time;
use axlauncher_lab_minecraft::JavaVersionId;
use serde_json::json;

fn version(name: &str) -> JavaVersionId {
    JavaVersionId::parse(name).expect("test version exists")
}

#[test]
fn new_projects_use_java_26_4_and_keep_their_version_after_reopening() {
    let mut project = RecipeProject::default();
    assert_eq!(project.selected_version, "26.4");
    switch_project_version(&mut project, version("1.12"));
    let bytes = serde_json::to_vec(&project).unwrap();
    let reopened: RecipeProject = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(reopened.selected_version, "1.12");
    assert_eq!(reopened, project);
}

#[test]
fn invalid_recipe_entries_are_rejected_without_dropping_data() {
    let mut value = serde_json::to_value(RecipeProject::default()).unwrap();
    let rows = value["recipes"].as_array_mut().unwrap();
    rows.push(json!({"id":"unrecognized","recipeType":"unknown"}));
    assert!(serde_json::from_value::<RecipeProject>(value).is_err());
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
fn time_conversion_preserves_the_upper_bound_without_wrapping() {
    use crate::versions::convert_cooking_time;
    let previous = version("26.2");
    let current = version("26.3");
    for kind in [RecipeType::Blasting, RecipeType::Smoking] {
        let time = |ticks| convert_cooking_time(Some(ticks), kind, previous, current);
        assert_eq!(time(u32::MAX / 2), Some(u32::MAX - 1));
        assert_eq!(time(u32::MAX / 2 + 1), Some(u32::MAX));
        assert_eq!(time(u32::MAX), Some(u32::MAX));
    }
    assert_eq!(
        convert_cooking_time(Some(121), RecipeType::Smelting, previous, current),
        Some(121)
    );
}

#[test]
fn project_round_trips_through_json_text() {
    let mut project = RecipeProject::default();
    project.recipes[0].slots.insert(
        RecipeSlot::CraftingResult,
        SlotValue::Item {
            extra: std::collections::BTreeMap::new(),
            id: "minecraft:stick".to_string(),
            count: Some(4),
        },
    );
    let text = serde_json::to_string_pretty(&project).unwrap();
    let parsed: RecipeProject = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed, project);
}

#[test]
fn slot_metadata_follows_an_item_when_edited_or_moved() {
    for mut value in [
        json!({"kind":"item","id":"minecraft:ice_ball"}),
        json!({"kind":"custom_item","uid":"custom"}),
        json!({"kind":"vanilla_tag","id":"minecraft:logs"}),
        json!({"kind":"custom_tag","uid":"tag"}),
    ] {
        value["extension"] = json!({"source": "editor","order": 5});
        let slot: SlotValue = serde_json::from_value(value.clone()).unwrap();
        let mut recipe = RecipeState::new(RecipeType::Crafting);
        recipe.slots.insert(RecipeSlot::Crafting1, slot);
        let mut moved = recipe.slots.remove(&RecipeSlot::Crafting1).unwrap();
        moved.set_count(3);
        recipe.slots.insert(RecipeSlot::Crafting2, moved);
        let result = serde_json::to_value(&recipe).unwrap();
        let updated = &result["slots"]["crafting.2"];
        assert_eq!(updated["extension"], value["extension"]);
        assert_eq!(updated["kind"], value["kind"]);
        if value["kind"] == "item" || value["kind"] == "custom_item" {
            assert_eq!(updated["count"], 3);
        }
        assert!(result["slots"].get("crafting.1").is_none());
    }
}
