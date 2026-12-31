// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod brewing;
mod cooking;
mod crafting;
mod smithing;

use std::fmt;

use axlauncher_lab_minecraft::JavaVersionId;
use serde_json::{Map, Value};

use crate::context::{ResolvedSlot, SlotContext};
use crate::formatter::JavaRecipeFormatter;
use crate::model::{RecipeSlot, RecipeState, SlotValue};
use crate::versions::is_recipe_type_available;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecipeError {
    UnsupportedType,
    UnsupportedPotion,
    InvalidJson(String),
    TagResult,
    MissingResource,
    PatternExhausted,
}

impl fmt::Display for RecipeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedType => {
                formatter.write_str("This recipe type is not supported by the selected version.")
            }
            Self::UnsupportedPotion => {
                formatter.write_str("This potion is unavailable in the selected Java version.")
            }
            Self::InvalidJson(detail) => write!(formatter, "Expected a JSON object: {detail}"),
            Self::TagResult => formatter.write_str("A result slot must contain an item"),
            Self::MissingResource => formatter.write_str("A referenced custom resource is missing"),
            Self::PatternExhausted => formatter.write_str("Ran out of pattern characters"),
        }
    }
}

impl std::error::Error for RecipeError {}

// no-trace: pure recipe JSON generation over in-memory state.
pub fn parse_recipe_json_object(source: &str) -> Result<Map<String, Value>, RecipeError> {
    let trimmed = source.trim();
    let value: Value = serde_json::from_str(if trimmed.is_empty() { "{}" } else { trimmed })
        .map_err(|error| RecipeError::InvalidJson(error.to_string()))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(RecipeError::InvalidJson(
            "expected a JSON object".to_string(),
        )),
    }
}

// no-trace: pure recipe JSON generation over in-memory state.
pub(crate) fn resolved_slot(
    state: &RecipeState,
    slot: RecipeSlot,
    context: &SlotContext,
) -> Option<ResolvedSlot> {
    state
        .slots
        .get(&slot)
        .and_then(|value| context.resolve(value))
}

// no-trace: pure recipe JSON generation over in-memory state.
pub fn generate_java_recipe(
    state: &RecipeState,
    version: JavaVersionId,
    context: &SlotContext,
) -> Result<Value, RecipeError> {
    if !is_recipe_type_available(version, state.recipe_type) {
        return Err(RecipeError::UnsupportedType);
    }
    if state.recipe_type == crate::model::RecipeType::Brewing
        && state
            .brewing
            .as_ref()
            .is_some_and(|options| !crate::versions::supports_brewing_options(version, options))
    {
        return Err(RecipeError::UnsupportedPotion);
    }
    let formatter = JavaRecipeFormatter::for_version(version);
    let map = match state.recipe_type {
        crate::model::RecipeType::Brewing => brewing::build(state, context)?,
        crate::model::RecipeType::Crafting => crafting::build(state, version, context, &formatter)?,
        crate::model::RecipeType::Smelting
        | crate::model::RecipeType::Blasting
        | crate::model::RecipeType::Smoking
        | crate::model::RecipeType::CampfireCooking => {
            cooking::build(state, version, context, &formatter)?
        }
        crate::model::RecipeType::Stonecutter => {
            cooking::build_stonecutter(state, version, context, &formatter)?
        }
        crate::model::RecipeType::Smithing
        | crate::model::RecipeType::SmithingTrim
        | crate::model::RecipeType::SmithingTransform => {
            smithing::build(state, version, context, &formatter)?
        }
    };
    Ok(Value::Object(map))
}

// no-trace: pure recipe JSON generation over in-memory state.
pub fn get_crafting_grid_values(state: &RecipeState) -> Vec<Option<SlotValue>> {
    crafting::grid_values(state)
}

// no-trace: pure recipe JSON generation over in-memory state.
pub(crate) fn insert_non_empty(map: &mut Map<String, Value>, key: &str, value: &str) {
    if !value.is_empty() {
        map.insert(key.to_string(), Value::String(value.to_string()));
    }
}

// no-trace: pure recipe JSON generation over in-memory state.
pub(crate) fn insert_show_notification(
    map: &mut Map<String, Value>,
    supported: bool,
    show_notification: bool,
) {
    if supported && !show_notification {
        map.insert("show_notification".to_string(), Value::Bool(false));
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/engine.rs"]
mod tests;
