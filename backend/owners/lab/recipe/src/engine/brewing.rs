// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Brewing recipe JSON with potion overrides and raw predicates.

use serde_json::{Map, Value};

use super::{RecipeError, parse_recipe_json_object};
use crate::context::SlotContext;
use crate::model::{BrewingState, RecipeSlot, RecipeState};

fn ingredient(
    state: &RecipeState,
    slot: RecipeSlot,
    source: &str,
    potion: &str,
    context: &SlotContext,
) -> Result<Value, RecipeError> {
    let mut predicate = parse_recipe_json_object(source)?;
    if let Some(resolved) =
        context.resolve(state.slots.get(&slot).ok_or(RecipeError::MissingResource)?)
    {
        let prefix = if resolved.is_tag { "#" } else { "" };
        predicate.insert(
            "item".to_string(),
            Value::String(format!("{prefix}{}", resolved.reference.raw_id())),
        );
    }
    if !potion.is_empty() {
        let mut contents = existing_object(predicate.get("potion_contents"));
        contents.insert("potions".to_string(), Value::String(potion.to_string()));
        predicate.insert("potion_contents".to_string(), Value::Object(contents));
    }
    Ok(Value::Object(predicate))
}

fn existing_object(value: Option<&Value>) -> Map<String, Value> {
    value
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn output(
    state: &RecipeState,
    brewing: &BrewingState,
    context: &SlotContext,
) -> Result<Value, RecipeError> {
    let result = super::resolved_slot(state, RecipeSlot::BrewingResult, context);
    if result.as_ref().is_some_and(|resolved| resolved.is_tag) {
        return Err(RecipeError::TagResult);
    }
    let mut components = parse_recipe_json_object(&brewing.output_components)?;
    if !brewing.output_potion.is_empty() {
        let mut contents = existing_object(components.get("minecraft:potion_contents"));
        contents.insert(
            "potion".to_string(),
            Value::String(brewing.output_potion.clone()),
        );
        components.insert(
            "minecraft:potion_contents".to_string(),
            Value::Object(contents),
        );
    }
    let mut map = Map::new();
    if let Some(resolved) = result {
        map.insert("id".to_string(), Value::String(resolved.reference.raw_id()));
    }
    if let Some(count) = state
        .slots
        .get(&RecipeSlot::BrewingResult)
        .and_then(|value| value.count())
    {
        map.insert("count".to_string(), Value::from(count));
    }
    if !components.is_empty() {
        map.insert("components".to_string(), Value::Object(components));
    }
    Ok(Value::Object(map))
}

/// Builds a brewing recipe JSON object.
pub(super) fn build(
    state: &RecipeState,
    context: &SlotContext,
) -> Result<Map<String, Value>, RecipeError> {
    let defaults = BrewingState::default();
    let brewing = state.brewing.as_ref().unwrap_or(&defaults);
    let input = ingredient(
        state,
        RecipeSlot::BrewingInput,
        &brewing.input_predicate,
        &brewing.input_potion,
        context,
    )?;
    let reagent = ingredient(
        state,
        RecipeSlot::BrewingReagent,
        &brewing.reagent_predicate,
        &brewing.reagent_potion,
        context,
    )?;
    let output = output(state, brewing, context)?;
    let mut map = Map::new();
    map.insert(
        "type".to_string(),
        Value::String("minecraft:brewing".to_string()),
    );
    map.insert("input".to_string(), input);
    map.insert("reagent".to_string(), reagent);
    map.insert("output".to_string(), output);
    Ok(map)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/recipe/src/engine/brewing.rs"]
mod tests;
