// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Smelting, blasting, smoking, campfire cooking and stonecutting JSON.

use axlauncher_lab_minecraft::{JavaVersionId, is_version_at_least};
use serde_json::{Map, Value};

use super::{RecipeError, insert_non_empty, insert_show_notification};
use crate::context::SlotContext;
use crate::formatter::JavaRecipeFormatter;
use crate::identifier::ItemRef;
use crate::model::{RecipeSlot, RecipeState};
use crate::versions::{default_cooking_time, supports_recipe_category, supports_show_notification};

/// Builds a cooking recipe JSON object.
pub(super) fn build(
    state: &RecipeState,
    version: JavaVersionId,
    context: &SlotContext,
    formatter: &JavaRecipeFormatter,
) -> Result<Map<String, Value>, RecipeError> {
    let base = match state.recipe_type {
        crate::model::RecipeType::Blasting => "blasting",
        crate::model::RecipeType::Smoking => "smoking",
        crate::model::RecipeType::CampfireCooking => "campfire_cooking",
        _ => "smelting",
    };
    let mut output = Map::new();
    output.insert("type".to_string(), Value::String(formatter.type_name(base)));
    if supports_recipe_category(version, state.recipe_type) {
        insert_non_empty(&mut output, "category", &state.category);
    }
    insert_non_empty(&mut output, "group", &state.group);
    insert_show_notification(
        &mut output,
        supports_show_notification(version, state.recipe_type, false),
        state.show_notification,
    );
    output.insert(
        "experience".to_string(),
        Value::from(state.cooking.experience),
    );
    output.insert(
        "cookingtime".to_string(),
        Value::from(
            state
                .cooking
                .time
                .unwrap_or_else(|| default_cooking_time(state.recipe_type, version)),
        ),
    );
    output.insert(
        "ingredient".to_string(),
        ingredient_or_empty(state, RecipeSlot::CookingIngredient, context, formatter)?,
    );
    let result_slot = RecipeSlot::CookingResult;
    let count = state
        .slots
        .get(&result_slot)
        .and_then(|value| value.count());
    let result = match super::resolved_slot(state, result_slot, context) {
        Some(resolved) if !resolved.is_tag => formatter.cooking_result(&resolved.reference, count),
        _ => Value::Object(Map::new()),
    };
    output.insert("result".to_string(), result);
    Ok(output)
}

fn ingredient_or_empty(
    state: &RecipeState,
    slot: RecipeSlot,
    context: &SlotContext,
    formatter: &JavaRecipeFormatter,
) -> Result<Value, RecipeError> {
    match super::resolved_slot(state, slot, context) {
        Some(resolved) => Ok(formatter.ingredient(&resolved.reference, resolved.is_tag)),
        None => Ok(Value::Object(Map::new())),
    }
}

/// Builds a stonecutting recipe JSON object.
pub(super) fn build_stonecutter(
    state: &RecipeState,
    version: JavaVersionId,
    context: &SlotContext,
    formatter: &JavaRecipeFormatter,
) -> Result<Map<String, Value>, RecipeError> {
    let mut output = Map::new();
    output.insert(
        "type".to_string(),
        Value::String(formatter.type_name("stonecutting")),
    );
    if !is_version_at_least(version, "26.1") {
        insert_non_empty(&mut output, "group", &state.group);
    }
    insert_show_notification(
        &mut output,
        supports_show_notification(version, state.recipe_type, false),
        state.show_notification,
    );
    output.insert(
        "ingredient".to_string(),
        ingredient_or_empty(state, RecipeSlot::StonecutterIngredient, context, formatter)?,
    );
    let count = state
        .slots
        .get(&RecipeSlot::StonecutterResult)
        .and_then(|value| value.count());
    let reference = super::resolved_slot(state, RecipeSlot::StonecutterResult, context)
        .map(|resolved| resolved.reference)
        .unwrap_or_else(|| ItemRef::parse("minecraft:air"));
    for (key, value) in formatter.stonecutter_result(&reference, count) {
        output.insert(key, value);
    }
    Ok(output)
}
