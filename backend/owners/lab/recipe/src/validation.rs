// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_lab_minecraft::JavaVersionId;

use crate::context::SlotContext;
use crate::engine::parse_recipe_json_object;
use crate::identifier::ItemRef;
use crate::model::{RecipeSlot, RecipeState, RecipeType, SlotValue};
use crate::versions::{
    is_recipe_type_available, result_slots_for_type, slot_keys_for_type, supports_item_tags,
    supports_smithing_trim_pattern,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeIssueCode {
    UnsupportedType,
    UnavailableResource,
    InvalidBrewingJson,
    InvalidResultCount,
    MissingIngredient,
    MissingResult,
    MissingTemplate,
    MissingBase,
    MissingAddition,
    MissingTrimPattern,
    TagInResult,
    MissingCustomItem,
    MissingCustomTag,
    InvalidIdentifier,
    TagsNotSupported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecipeIssue {
    pub code: RecipeIssueCode,
    pub slot: Option<RecipeSlot>,
}

fn issue(code: RecipeIssueCode) -> RecipeIssue {
    RecipeIssue { code, slot: None }
}

fn slot_issue(code: RecipeIssueCode, slot: RecipeSlot) -> RecipeIssue {
    RecipeIssue {
        code,
        slot: Some(slot),
    }
}

pub(super) fn valid_identifier_part(value: &str, allow_slash: bool) -> bool {
    if value
        .split('/')
        .any(|segment| matches!(segment, "" | "." | ".."))
    {
        return false;
    }
    value.chars().all(|character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '_' | '.' | '-')
            || (allow_slash && character == '/')
    })
}

// no-trace: pure resource identifier validation.
pub fn canonical_resource_id(value: &str) -> Option<String> {
    let reference = ItemRef::parse(value);
    if reference.data.is_some()
        || !valid_identifier_part(&reference.namespace, false)
        || !valid_identifier_part(&reference.id, true)
    {
        return None;
    }
    Some(reference.raw_id())
}

fn resolved_id(value: &SlotValue, context: &SlotContext) -> Option<String> {
    match value {
        SlotValue::CustomItem { uid, .. } => context.custom_item(uid).map(|item| item.id.clone()),
        SlotValue::CustomTag { uid, .. } => context.custom_tag(uid).map(|tag| tag.id.clone()),
        SlotValue::Item { id, .. } | SlotValue::VanillaTag { id, .. } => Some(id.clone()),
    }
}

fn has_invalid_identifier(value: &SlotValue, context: &SlotContext) -> bool {
    let Some(id) = resolved_id(value, context) else {
        return false;
    };
    let reference = ItemRef::parse(&id);
    !valid_identifier_part(&reference.namespace, false)
        || !valid_identifier_part(&reference.id, true)
}

fn slot_issues(
    state: &RecipeState,
    version: JavaVersionId,
    context: &SlotContext,
) -> Vec<RecipeIssue> {
    let input_slots = slot_keys_for_type(state.recipe_type);
    let result_slots = result_slots_for_type(state.recipe_type);
    let mut issues = Vec::new();
    let mut has_tag = false;
    for (slot, value) in &state.slots {
        if !input_slots.contains(slot) && !result_slots.contains(slot) {
            continue;
        }
        has_tag |= value.is_tag();
        if matches!(value, SlotValue::CustomItem { uid, .. } if context.custom_item(uid).is_none())
        {
            issues.push(slot_issue(RecipeIssueCode::MissingCustomItem, *slot));
        }
        if matches!(value, SlotValue::CustomTag { uid, .. } if context.custom_tag(uid).is_none()) {
            issues.push(slot_issue(RecipeIssueCode::MissingCustomTag, *slot));
        }
        if value.is_tag() && result_slots.contains(slot) {
            issues.push(slot_issue(RecipeIssueCode::TagInResult, *slot));
        }
        if has_invalid_identifier(value, context) {
            issues.push(slot_issue(RecipeIssueCode::InvalidIdentifier, *slot));
        }
    }
    if has_tag && !supports_item_tags(version) {
        issues.push(issue(RecipeIssueCode::TagsNotSupported));
    }
    issues
}

fn brewing_issues(state: &RecipeState) -> Vec<RecipeIssue> {
    let mut issues = Vec::new();
    if let Some(count) = state
        .slots
        .get(&RecipeSlot::BrewingResult)
        .and_then(SlotValue::count)
        && !(1..=99).contains(&count)
    {
        issues.push(issue(RecipeIssueCode::InvalidResultCount));
    }
    let brewing = state.brewing.clone().unwrap_or_default();
    let sources = [
        &brewing.input_predicate,
        &brewing.reagent_predicate,
        &brewing.output_components,
    ];
    if sources
        .iter()
        .any(|source| parse_recipe_json_object(source).is_err())
    {
        issues.push(issue(RecipeIssueCode::InvalidBrewingJson));
    }
    issues
}

fn has_crafting_ingredient(state: &RecipeState) -> bool {
    [
        RecipeSlot::Crafting1,
        RecipeSlot::Crafting2,
        RecipeSlot::Crafting3,
        RecipeSlot::Crafting4,
        RecipeSlot::Crafting5,
        RecipeSlot::Crafting6,
        RecipeSlot::Crafting7,
        RecipeSlot::Crafting8,
        RecipeSlot::Crafting9,
    ]
    .iter()
    .any(|slot| state.slots.contains_key(slot))
}

fn require_all(
    state: &RecipeState,
    slots: &[RecipeSlot],
    code: RecipeIssueCode,
) -> Option<RecipeIssue> {
    slots
        .iter()
        .any(|slot| !state.slots.contains_key(slot))
        .then(|| issue(code))
}

fn crafting_or_brewing_issues(state: &RecipeState) -> Vec<RecipeIssue> {
    let mut issues = Vec::new();
    match state.recipe_type {
        RecipeType::Brewing => {
            if !state.slots.contains_key(&RecipeSlot::BrewingInput)
                || !state.slots.contains_key(&RecipeSlot::BrewingReagent)
            {
                issues.push(issue(RecipeIssueCode::MissingIngredient));
            }
            if !state.slots.contains_key(&RecipeSlot::BrewingResult) {
                issues.push(issue(RecipeIssueCode::MissingResult));
            }
        }
        RecipeType::Crafting => {
            if !has_crafting_ingredient(state) {
                issues.push(issue(RecipeIssueCode::MissingIngredient));
            }
            if !state.slots.contains_key(&RecipeSlot::CraftingResult) {
                issues.push(issue(RecipeIssueCode::MissingResult));
            }
        }
        _ => {}
    }
    issues
}

fn single_input_issues(state: &RecipeState) -> Vec<RecipeIssue> {
    let (ingredient, result) = match state.recipe_type {
        RecipeType::Stonecutter => (
            RecipeSlot::StonecutterIngredient,
            RecipeSlot::StonecutterResult,
        ),
        _ => (RecipeSlot::CookingIngredient, RecipeSlot::CookingResult),
    };
    [
        require_all(state, &[ingredient], RecipeIssueCode::MissingIngredient),
        require_all(state, &[result], RecipeIssueCode::MissingResult),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn smithing_issues(state: &RecipeState, version: JavaVersionId) -> Vec<RecipeIssue> {
    let mut issues = Vec::new();
    if state.recipe_type != RecipeType::Smithing {
        issues.extend(require_all(
            state,
            &[RecipeSlot::SmithingTemplate],
            RecipeIssueCode::MissingTemplate,
        ));
    }
    issues.extend(require_all(
        state,
        &[RecipeSlot::SmithingBase],
        RecipeIssueCode::MissingBase,
    ));
    issues.extend(require_all(
        state,
        &[RecipeSlot::SmithingAddition],
        RecipeIssueCode::MissingAddition,
    ));
    if state.recipe_type == RecipeType::SmithingTransform {
        issues.extend(require_all(
            state,
            &[RecipeSlot::SmithingResult],
            RecipeIssueCode::MissingResult,
        ));
    }
    if state.recipe_type == RecipeType::SmithingTrim
        && supports_smithing_trim_pattern(version)
        && state.smithing.trim_pattern.trim().is_empty()
    {
        issues.push(issue(RecipeIssueCode::MissingTrimPattern));
    }
    issues
}

fn type_issues(state: &RecipeState, version: JavaVersionId) -> Vec<RecipeIssue> {
    match state.recipe_type {
        RecipeType::Brewing | RecipeType::Crafting => crafting_or_brewing_issues(state),
        RecipeType::Smelting
        | RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking
        | RecipeType::Stonecutter => single_input_issues(state),
        RecipeType::Smithing | RecipeType::SmithingTrim | RecipeType::SmithingTransform => {
            smithing_issues(state, version)
        }
    }
}

// no-trace: pure recipe validation over in-memory state.
pub fn validate_recipe(
    state: &RecipeState,
    version: JavaVersionId,
    context: &SlotContext,
) -> Vec<RecipeIssue> {
    let mut issues = Vec::new();
    if !is_recipe_type_available(version, state.recipe_type) {
        issues.push(issue(RecipeIssueCode::UnsupportedType));
    }
    issues.extend(slot_issues(state, version, context));
    if state.recipe_type == RecipeType::Brewing {
        if state
            .brewing
            .as_ref()
            .is_some_and(|options| !crate::versions::supports_brewing_options(version, options))
        {
            issues.push(issue(RecipeIssueCode::UnavailableResource));
        }
        issues.extend(brewing_issues(state));
    }
    issues.extend(type_issues(state, version));
    issues
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/validation.rs"]
mod tests;
