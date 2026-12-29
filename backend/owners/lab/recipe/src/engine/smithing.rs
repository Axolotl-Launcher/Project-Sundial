// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Legacy smithing, smithing trim and smithing transform JSON.

use axlauncher_lab_minecraft::JavaVersionId;
use serde_json::{Map, Value};

use super::{RecipeError, insert_show_notification};
use crate::context::SlotContext;
use crate::formatter::JavaRecipeFormatter;
use crate::model::{RecipeSlot, RecipeState, RecipeType};
use crate::versions::{supports_show_notification, supports_smithing_trim_pattern};

fn ingredient(
    state: &RecipeState,
    slot: RecipeSlot,
    context: &SlotContext,
    formatter: &JavaRecipeFormatter,
) -> Value {
    match super::resolved_slot(state, slot, context) {
        Some(resolved) => formatter.ingredient(&resolved.reference, resolved.is_tag),
        None => Value::Object(Map::new()),
    }
}

fn result(state: &RecipeState, context: &SlotContext, formatter: &JavaRecipeFormatter) -> Value {
    match super::resolved_slot(state, RecipeSlot::SmithingResult, context) {
        Some(resolved) if !resolved.is_tag => formatter.result(&resolved.reference, None),
        _ => Value::Object(Map::new()),
    }
}

/// Builds a smithing family recipe JSON object.
pub(super) fn build(
    state: &RecipeState,
    version: JavaVersionId,
    context: &SlotContext,
    formatter: &JavaRecipeFormatter,
) -> Result<Map<String, Value>, RecipeError> {
    if state.recipe_type == RecipeType::Smithing {
        let mut output = Map::new();
        output.insert(
            "type".to_string(),
            Value::String(formatter.type_name("smithing")),
        );
        output.insert("result".to_string(), result(state, context, formatter));
        output.insert(
            "base".to_string(),
            ingredient(state, RecipeSlot::SmithingBase, context, formatter),
        );
        output.insert(
            "addition".to_string(),
            ingredient(state, RecipeSlot::SmithingAddition, context, formatter),
        );
        return Ok(output);
    }
    let base = if state.recipe_type == RecipeType::SmithingTrim {
        "smithing_trim"
    } else {
        "smithing_transform"
    };
    let mut output = Map::new();
    output.insert("type".to_string(), Value::String(formatter.type_name(base)));
    insert_show_notification(
        &mut output,
        supports_show_notification(version, state.recipe_type, false),
        state.show_notification,
    );
    output.insert(
        "template".to_string(),
        ingredient(state, RecipeSlot::SmithingTemplate, context, formatter),
    );
    output.insert(
        "base".to_string(),
        ingredient(state, RecipeSlot::SmithingBase, context, formatter),
    );
    output.insert(
        "addition".to_string(),
        ingredient(state, RecipeSlot::SmithingAddition, context, formatter),
    );
    if state.recipe_type == RecipeType::SmithingTrim {
        if supports_smithing_trim_pattern(version) && !state.smithing.trim_pattern.is_empty() {
            output.insert(
                "pattern".to_string(),
                Value::String(state.smithing.trim_pattern.clone()),
            );
        }
        return Ok(output);
    }
    output.insert("result".to_string(), result(state, context, formatter));
    Ok(output)
}
