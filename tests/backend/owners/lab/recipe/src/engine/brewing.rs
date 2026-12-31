// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::*;
use crate::context::SlotContext;
use crate::model::{
    BrewingState, CustomItem, CustomTag, RecipeSlot, RecipeState, RecipeType, SlotValue,
};
use crate::validation::{RecipeIssueCode, validate_recipe};
use axlauncher_lab_minecraft::{ItemInfo, JavaVersionId};
use serde_json::json;
use std::collections::BTreeMap;

fn version(name: &str) -> JavaVersionId {
    JavaVersionId::parse(name).expect("test version exists")
}

fn context() -> SlotContext {
    let items = [ItemInfo {
        id: "minecraft:potion".to_string(),
        name: "Potion".to_string(),
        texture: None,
    }];
    SlotContext::from_parts(items, BTreeMap::new(), &[], &[])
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
        extra: BTreeMap::new(),
        uid: "uid-1".to_string(),
        id: "custom:gem".to_string(),
        name: "Gem".to_string(),
        texture: String::new(),
        created_at: String::new(),
    }];
    let custom_tags = vec![CustomTag {
        extra: BTreeMap::new(),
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
            extra: BTreeMap::new(),
            uid: "uid-1".to_string(),
            count: None,
        },
    );
    put(
        &mut state,
        RecipeSlot::Crafting2,
        SlotValue::CustomTag {
            extra: BTreeMap::new(),
            uid: "uid-2".to_string(),
        },
    );
    put(
        &mut state,
        RecipeSlot::CraftingResult,
        SlotValue::CustomItem {
            extra: BTreeMap::new(),
            uid: "uid-1".to_string(),
            count: None,
        },
    );
    let output = generate_java_recipe(&state, version("1.21.2"), &ctx).unwrap();
    assert_eq!(output["ingredients"], json!(["custom:gem", "#custom:gems"]));
    assert_eq!(output["result"], json!({"id": "custom:gem"}));
}

#[test]
fn freezing_potions_match_java_26_4_and_cannot_be_exported_to_26_3() {
    let mut state = brewing_state();
    put(
        &mut state,
        RecipeSlot::BrewingReagent,
        slot_item("minecraft:ice_ball"),
    );
    let options = state.brewing.as_mut().unwrap();
    options.input_potion = "minecraft:awkward".into();
    options.output_potion = "minecraft:freezing".into();
    let current = version("26.4");
    let previous = version("26.3");
    let ctx = context();
    assert!(validate_recipe(&state, current, &ctx).is_empty());
    assert_eq!(
        generate_java_recipe(&state, current, &ctx).unwrap(),
        json!({
            "type": "minecraft:brewing",
            "input": {"item": "minecraft:potion", "potion_contents": {"potions": "minecraft:awkward"}},
            "reagent": {"item":"minecraft:ice_ball"},
            "output": {"id": "minecraft:potion","components": {"minecraft:potion_contents":{"potion":"minecraft:freezing"}}}
        })
    );
    for id in ["minecraft:freezing", "minecraft:long_freezing"] {
        state.brewing.as_mut().unwrap().output_potion = id.to_string();
        assert_eq!(
            generate_java_recipe(&state, previous, &ctx),
            Err(RecipeError::UnsupportedPotion)
        );
        assert!(
            validate_recipe(&state, previous, &ctx)
                .iter()
                .any(|issue| issue.code == RecipeIssueCode::UnavailableResource)
        );
        assert!(generate_java_recipe(&state, current, &ctx).is_ok());
    }
    assert!(crate::is_potion_available(previous, "example:freezing"));
}
