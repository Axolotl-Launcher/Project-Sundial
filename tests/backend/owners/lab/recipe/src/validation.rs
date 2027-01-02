// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::model::{BrewingState, CustomItem, CustomTag, RecipeState};
use axlauncher_lab_minecraft::{ItemInfo, JavaVersionId};
use std::collections::BTreeMap;

fn version(name: &str) -> JavaVersionId {
    JavaVersionId::parse(name).expect("test version exists")
}

fn context(custom_items: &[CustomItem], custom_tags: &[CustomTag]) -> SlotContext {
    let items = [ItemInfo {
        id: "minecraft:stick".to_string(),
        name: "Stick".to_string(),
        texture: None,
    }];
    SlotContext::from_parts(items, BTreeMap::new(), custom_items, custom_tags)
}

fn item(id: &str) -> SlotValue {
    SlotValue::Item {
        extra: BTreeMap::new(),
        id: id.to_string(),
        count: None,
    }
}

fn codes(issues: &[RecipeIssue]) -> Vec<RecipeIssueCode> {
    issues.iter().map(|issue| issue.code).collect()
}

#[test]
fn canonical_resource_ids_accept_namespaced_paths_and_reject_bad_segments() {
    assert_eq!(
        canonical_resource_id("minecraft:iron_ingot").as_deref(),
        Some("minecraft:iron_ingot")
    );
    assert_eq!(
        canonical_resource_id("stick").as_deref(),
        Some("minecraft:stick")
    );
    assert_eq!(
        canonical_resource_id("axolotl:logs/oak").as_deref(),
        Some("axolotl:logs/oak")
    );
    for bad in [
        "",
        "not a valid id",
        "#../invalid",
        "Minecraft:Stick",
        "minecraft:",
        "minecraft:stone:1",
        "minecraft:../oak",
    ] {
        assert_eq!(canonical_resource_id(bad), None, "{bad}");
    }
}

#[test]
fn reports_missing_ingredients_and_results_per_type() {
    let ctx = context(&[], &[]);
    let crafting = RecipeState::new(RecipeType::Crafting);
    assert_eq!(
        codes(&validate_recipe(&crafting, version("1.21"), &ctx)),
        vec![
            RecipeIssueCode::MissingIngredient,
            RecipeIssueCode::MissingResult
        ]
    );
    let trim = RecipeState::new(RecipeType::SmithingTrim);
    assert_eq!(
        codes(&validate_recipe(&trim, version("1.21.5"), &ctx)),
        vec![
            RecipeIssueCode::MissingTemplate,
            RecipeIssueCode::MissingBase,
            RecipeIssueCode::MissingAddition,
            RecipeIssueCode::MissingTrimPattern
        ]
    );
}

#[test]
fn rejects_tags_in_result_slots_and_missing_custom_resources() {
    let item = CustomItem {
        extra: BTreeMap::new(),
        uid: "uid".to_string(),
        id: "custom:gem".to_string(),
        name: "Gem".to_string(),
        created_at: String::new(),
    };
    let ctx = context(&[item], &[]);
    let mut state = RecipeState::new(RecipeType::Crafting);
    state.slots.insert(
        RecipeSlot::Crafting1,
        SlotValue::CustomItem {
            extra: BTreeMap::new(),
            uid: "uid".to_string(),
            count: None,
        },
    );
    state.slots.insert(
        RecipeSlot::Crafting2,
        SlotValue::CustomItem {
            extra: BTreeMap::new(),
            uid: "missing".to_string(),
            count: None,
        },
    );
    state.slots.insert(
        RecipeSlot::CraftingResult,
        SlotValue::VanillaTag {
            extra: BTreeMap::new(),
            id: "minecraft:planks".to_string(),
        },
    );
    let issues = validate_recipe(&state, version("1.21"), &ctx);
    assert!(issues.iter().any(|issue| {
        issue.code == RecipeIssueCode::MissingCustomItem
            && issue.slot == Some(RecipeSlot::Crafting2)
    }));
    assert!(issues.iter().any(|issue| {
        issue.code == RecipeIssueCode::TagInResult && issue.slot == Some(RecipeSlot::CraftingResult)
    }));
}

#[test]
fn rejects_item_tags_before_1_13_and_invalid_identifiers() {
    let ctx = context(&[], &[]);
    let mut state = RecipeState::new(RecipeType::Crafting);
    state.slots.insert(
        RecipeSlot::Crafting1,
        SlotValue::Item {
            extra: BTreeMap::new(),
            id: "Bad Id".to_string(),
            count: None,
        },
    );
    state.slots.insert(
        RecipeSlot::CraftingResult,
        SlotValue::VanillaTag {
            extra: BTreeMap::new(),
            id: "minecraft:planks".to_string(),
        },
    );
    let issues = validate_recipe(&state, version("1.12"), &ctx);
    let found = codes(&issues);
    assert!(found.contains(&RecipeIssueCode::TagsNotSupported));
    assert!(found.contains(&RecipeIssueCode::InvalidIdentifier));
    assert!(found.contains(&RecipeIssueCode::TagInResult));
}

#[test]
fn ignores_stale_slots_from_other_recipe_types() {
    let ctx = context(&[], &[]);
    let mut state = RecipeState::new(RecipeType::Crafting);
    state
        .slots
        .insert(RecipeSlot::Crafting1, item("minecraft:stick"));
    state
        .slots
        .insert(RecipeSlot::CraftingResult, item("minecraft:stick"));
    state.slots.insert(
        RecipeSlot::BrewingResult,
        SlotValue::VanillaTag {
            extra: BTreeMap::new(),
            id: "Bad Tag".to_string(),
        },
    );
    state.slots.insert(
        RecipeSlot::CookingIngredient,
        SlotValue::CustomItem {
            extra: BTreeMap::new(),
            uid: "missing".to_string(),
            count: None,
        },
    );
    let issues = validate_recipe(&state, version("1.12"), &ctx);
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn brewing_result_count_must_stay_within_1_to_99() {
    let ctx = context(&[], &[]);
    let mut state = RecipeState::new(RecipeType::Brewing);
    state
        .slots
        .insert(RecipeSlot::BrewingInput, item("minecraft:potion"));
    state
        .slots
        .insert(RecipeSlot::BrewingReagent, item("minecraft:nether_wart"));
    state.slots.insert(
        RecipeSlot::BrewingResult,
        SlotValue::Item {
            extra: BTreeMap::new(),
            id: "minecraft:potion".to_string(),
            count: Some(100),
        },
    );
    state.brewing = Some(BrewingState::default());
    let issues = validate_recipe(&state, version("26.3"), &ctx);
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == RecipeIssueCode::InvalidResultCount)
    );
    assert!(
        !issues
            .iter()
            .any(|issue| issue.code == RecipeIssueCode::MissingResult)
    );
}
