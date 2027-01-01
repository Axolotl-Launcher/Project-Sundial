// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};

use crate::context::SlotContext;
use crate::identifier::ItemRef;
use crate::model::{NameMode, RecipeSlot, RecipeState, RecipeType, SlotValue};

const FALLBACK_NAME: &str = "recipe";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedRecipeNaming {
    pub auto_name: String,
    pub resolved_name: String,
    pub sidebar_title: String,
}

// no-trace: pure recipe name derivation over in-memory state.
pub fn sanitize_recipe_name(value: &str) -> String {
    let lowered = value.trim().to_lowercase();
    let mut output = String::with_capacity(lowered.len());
    let mut pending_separator = false;
    for character in lowered.chars() {
        if !(character.is_ascii_lowercase() || character.is_ascii_digit()) {
            pending_separator = true;
            continue;
        }
        if pending_separator && !output.is_empty() {
            output.push('_');
        }
        pending_separator = false;
        output.push(character);
    }
    output
}

fn ensure_name(value: &str) -> String {
    let sanitized = sanitize_recipe_name(value);
    if sanitized.is_empty() {
        FALLBACK_NAME.to_string()
    } else {
        sanitized
    }
}

fn unique_non_empty(values: Vec<Option<String>>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .flatten()
        .filter(|value| !value.is_empty())
        .filter(|value| seen.insert(value.clone()))
        .collect()
}

fn item_slug(value: Option<&SlotValue>, context: &SlotContext) -> Option<String> {
    let id = match value? {
        SlotValue::CustomItem { uid, .. } => {
            context.custom_item(uid).map(|item| item.id.as_str())?
        }
        SlotValue::CustomTag { uid, .. } => context.custom_tag(uid).map(|tag| tag.id.as_str())?,
        SlotValue::Item { id, .. } | SlotValue::VanillaTag { id, .. } => id.as_str(),
    };
    let reference = ItemRef::parse(id);
    let raw = reference.raw_id();
    let base = raw
        .strip_prefix("minecraft:")
        .map(str::to_string)
        .unwrap_or_else(|| raw.replace(':', "_"));
    let slug = sanitize_recipe_name(&base);
    if slug.is_empty() {
        return None;
    }
    match reference.data {
        Some(data) if data != 0 => Some(format!("{slug}_data_{data}")),
        _ => Some(slug),
    }
}

fn cooking_candidates(recipe: &RecipeState, context: &SlotContext) -> Vec<String> {
    let result = item_slug(recipe.slots.get(&RecipeSlot::CookingResult), context);
    let ingredient = item_slug(recipe.slots.get(&RecipeSlot::CookingIngredient), context);
    let suffix = match recipe.recipe_type {
        RecipeType::Blasting => "blasting",
        RecipeType::Smoking => "smoking",
        RecipeType::CampfireCooking => "campfire_cooking",
        _ => "smelting",
    };
    if recipe.recipe_type != RecipeType::Smelting {
        return unique_non_empty(vec![
            result.map(|result| format!("{result}_from_{suffix}")),
            ingredient.map(|ingredient| format!("{ingredient}_{suffix}")),
            Some(ensure_name(suffix)),
        ]);
    }
    let combined = match (&result, &ingredient) {
        (Some(result), Some(ingredient)) => Some(format!("{result}_from_{suffix}_{ingredient}")),
        _ => None,
    };
    unique_non_empty(vec![
        result
            .clone()
            .map(|result| format!("{result}_from_{suffix}")),
        ingredient.map(|ingredient| format!("{ingredient}_{suffix}")),
        combined,
        result,
        Some(ensure_name(suffix)),
    ])
}

// no-trace: pure recipe name derivation over in-memory state.
pub fn get_auto_name_candidates(recipe: &RecipeState, context: &SlotContext) -> Vec<String> {
    match recipe.recipe_type {
        RecipeType::Brewing => {
            let result = item_slug(recipe.slots.get(&RecipeSlot::BrewingResult), context)
                .unwrap_or_else(|| "potion".to_string());
            let potion = recipe
                .brewing
                .as_ref()
                .map(|brewing| brewing.output_potion.replace("minecraft:", ""))
                .unwrap_or_default();
            vec![ensure_name(&format!("{result}_{potion}_brewing"))]
        }
        RecipeType::Crafting => unique_non_empty(vec![
            item_slug(recipe.slots.get(&RecipeSlot::CraftingResult), context)
                .or_else(|| Some("crafting_recipe".to_string())),
        ]),
        RecipeType::Smelting
        | RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking => cooking_candidates(recipe, context),
        RecipeType::Stonecutter => {
            let result = item_slug(recipe.slots.get(&RecipeSlot::StonecutterResult), context);
            let ingredient = item_slug(
                recipe.slots.get(&RecipeSlot::StonecutterIngredient),
                context,
            );
            let base = match (&result, &ingredient) {
                (Some(result), Some(ingredient)) => {
                    format!("{result}_from_{ingredient}_stonecutting")
                }
                (Some(result), None) => format!("{result}_stonecutting"),
                (None, Some(ingredient)) => format!("{ingredient}_stonecutting"),
                (None, None) => "stonecutting_recipe".to_string(),
            };
            vec![ensure_name(&base)]
        }
        RecipeType::SmithingTrim => {
            let template = item_slug(recipe.slots.get(&RecipeSlot::SmithingTemplate), context);
            vec![
                template
                    .map(|template| format!("{template}_smithing_trim"))
                    .unwrap_or_else(|| "smithing_trim".to_string()),
            ]
        }
        RecipeType::Smithing | RecipeType::SmithingTransform => {
            let result = item_slug(recipe.slots.get(&RecipeSlot::SmithingResult), context);
            let base_item = item_slug(recipe.slots.get(&RecipeSlot::SmithingBase), context);
            let base = match (result, base_item) {
                (Some(result), _) => format!("{result}_smithing"),
                (None, Some(base_item)) => format!("{base_item}_smithing"),
                (None, None) => "smithing_recipe".to_string(),
            };
            vec![ensure_name(&base)]
        }
    }
}

// no-trace: pure recipe name derivation over in-memory state.
pub fn get_auto_recipe_name(recipe: &RecipeState, context: &SlotContext) -> String {
    get_auto_name_candidates(recipe, context)
        .into_iter()
        .next()
        .unwrap_or_else(|| FALLBACK_NAME.to_string())
}

fn result_slot_for_type(recipe_type: RecipeType) -> Option<RecipeSlot> {
    match recipe_type {
        RecipeType::Brewing => Some(RecipeSlot::BrewingResult),
        RecipeType::Crafting => Some(RecipeSlot::CraftingResult),
        RecipeType::Smelting
        | RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking => Some(RecipeSlot::CookingResult),
        RecipeType::Stonecutter => Some(RecipeSlot::StonecutterResult),
        RecipeType::Smithing | RecipeType::SmithingTransform => Some(RecipeSlot::SmithingResult),
        RecipeType::SmithingTrim => None,
    }
}

fn sidebar_title(recipe: &RecipeState, context: &SlotContext) -> String {
    let Some(slot) = result_slot_for_type(recipe.recipe_type) else {
        return String::new();
    };
    match recipe.slots.get(&slot) {
        Some(SlotValue::CustomItem { uid, .. }) => context
            .custom_item(uid)
            .map(|item| item.name.clone())
            .unwrap_or_default(),
        Some(SlotValue::Item { id, .. }) => context
            .item(id)
            .map(|item| item.name.clone())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

struct NameEntry {
    id: String,
    fixed_name: Option<String>,
    possible_names: Vec<String>,
}

fn reserve_name(base: &str, used: &mut HashSet<String>) -> String {
    if !used.contains(base) {
        used.insert(base.to_string());
        return base.to_string();
    }
    let mut index = 2;
    loop {
        let candidate = format!("{base}_{index}");
        if !used.contains(&candidate) {
            used.insert(candidate.clone());
            return candidate;
        }
        index += 1;
    }
}

fn assign_unique_names(entries: &[NameEntry]) -> HashMap<String, String> {
    let mut used: HashSet<String> = HashSet::new();
    let mut names: HashMap<String, String> = HashMap::new();
    for entry in entries {
        if let Some(fixed) = &entry.fixed_name {
            let selected = reserve_name(fixed, &mut used);
            names.insert(entry.id.clone(), selected);
        }
    }
    for entry in entries {
        if entry.fixed_name.is_some() {
            continue;
        }
        let possible = unique_non_empty(
            entry
                .possible_names
                .iter()
                .map(|name| Some(name.clone()))
                .collect(),
        );
        let possible = if possible.is_empty() {
            vec![FALLBACK_NAME.to_string()]
        } else {
            possible
        };
        if let Some(existing) = possible.iter().find(|name| !used.contains(*name)) {
            names.insert(entry.id.clone(), existing.clone());
            used.insert(existing.clone());
            continue;
        }
        let base = possible
            .last()
            .cloned()
            .unwrap_or_else(|| FALLBACK_NAME.to_string());
        let selected = reserve_name(&base, &mut used);
        names.insert(entry.id.clone(), selected);
    }
    names
}

// no-trace: pure recipe name derivation over in-memory state.
pub fn resolve_recipe_names(
    recipes: &[RecipeState],
    context: &SlotContext,
) -> HashMap<String, ResolvedRecipeNaming> {
    let entries: Vec<NameEntry> = recipes
        .iter()
        .map(|recipe| {
            let manual = (recipe.name_mode == NameMode::Manual)
                .then(|| sanitize_recipe_name(&recipe.name))
                .filter(|name| !name.is_empty());
            NameEntry {
                id: recipe.id.clone(),
                fixed_name: manual,
                possible_names: get_auto_name_candidates(recipe, context),
            }
        })
        .collect();
    let assigned = assign_unique_names(&entries);
    recipes
        .iter()
        .map(|recipe| {
            let auto_name = get_auto_recipe_name(recipe, context);
            let resolved_name = assigned
                .get(&recipe.id)
                .cloned()
                .unwrap_or_else(|| auto_name.clone());
            (
                recipe.id.clone(),
                ResolvedRecipeNaming {
                    auto_name,
                    resolved_name,
                    sidebar_title: sidebar_title(recipe, context),
                },
            )
        })
        .collect()
}

// no-trace: pure recipe name derivation over in-memory state.
pub fn get_current_recipe_name(
    recipe: &RecipeState,
    recipes: &[RecipeState],
    context: &SlotContext,
) -> ResolvedRecipeNaming {
    resolve_recipe_names(recipes, context)
        .remove(&recipe.id)
        .unwrap_or_else(|| ResolvedRecipeNaming {
            auto_name: get_auto_recipe_name(recipe, context),
            resolved_name: get_auto_recipe_name(recipe, context),
            sidebar_title: sidebar_title(recipe, context),
        })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/naming.rs"]
mod tests;
