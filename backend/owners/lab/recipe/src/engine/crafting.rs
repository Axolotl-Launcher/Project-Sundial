// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shaped and shapeless crafting JSON with pattern key assignment.

use std::collections::{HashMap, HashSet};

use axlauncher_lab_minecraft::JavaVersionId;
use serde_json::{Map, Value};

use super::{RecipeError, insert_non_empty, insert_show_notification};
use crate::context::{ResolvedSlot, SlotContext};
use crate::formatter::JavaRecipeFormatter;
use crate::model::{RecipeSlot, RecipeState, SlotValue};
use crate::versions::{supports_recipe_category, supports_show_notification};

/// The nine crafting grid slots in row-major order.
pub const CRAFTING_GRID_SLOTS: [RecipeSlot; 9] = [
    RecipeSlot::Crafting1,
    RecipeSlot::Crafting2,
    RecipeSlot::Crafting3,
    RecipeSlot::Crafting4,
    RecipeSlot::Crafting5,
    RecipeSlot::Crafting6,
    RecipeSlot::Crafting7,
    RecipeSlot::Crafting8,
    RecipeSlot::Crafting9,
];

const TWO_BY_TWO_DISABLED_INDICES: [usize; 5] = [2, 5, 6, 7, 8];
const PATTERN_CHARACTERS: &str = "#ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

const DINNERBONE_RULES: [(&str, &[&str]); 8] = [
    ("/", &["stick", "rod", "torch", "arrow", "bone"]),
    ("_", &["slab", "carpet", "paper", "map"]),
    ("=", &["ingot", "brick"]),
    (".", &["nugget", "dust", "powder", "seed", "redstone"]),
    (
        "o",
        &[
            "diamond", "emerald", "quartz", "shard", "pearl", "ball", "egg",
        ],
    ),
    ("~", &["string", "vine"]),
    (")", &["bow"]),
    ("u", &["bucket", "bottle"]),
];

/// The grid values with the 2x2 restriction applied.
pub(super) fn grid_values(state: &RecipeState) -> Vec<Option<SlotValue>> {
    CRAFTING_GRID_SLOTS
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            if state.crafting.two_by_two && TWO_BY_TWO_DISABLED_INDICES.contains(&index) {
                return None;
            }
            state.slots.get(slot).cloned()
        })
        .collect()
}

fn dinnerbone_challenge(path: &str, is_tag: bool) -> Option<char> {
    if is_tag {
        return None;
    }
    let normalized = path.to_lowercase();
    DINNERBONE_RULES
        .iter()
        .find(|(_, keywords)| keywords.iter().any(|keyword| normalized.contains(keyword)))
        .map(|(character, _)| character.chars().next().unwrap_or('#'))
}

fn key_candidates(path: &str, is_tag: bool) -> Vec<char> {
    let mut candidates = Vec::new();
    candidates.extend(dinnerbone_challenge(path, is_tag));
    let words: Vec<&str> = path
        .split(|character: char| !character.is_ascii_alphabetic())
        .filter(|word| !word.is_empty())
        .collect();
    for word in &words {
        if let Some(first) = word.chars().next() {
            candidates.push(first.to_ascii_uppercase());
            candidates.push(first.to_ascii_lowercase());
        }
    }
    for character in path.chars().filter(char::is_ascii_alphabetic) {
        candidates.push(character.to_ascii_uppercase());
        candidates.push(character.to_ascii_lowercase());
    }
    candidates
}

fn pick_key_name(path: &str, is_tag: bool, used_keys: &HashSet<char>) -> Result<char, RecipeError> {
    for candidate in key_candidates(path, is_tag) {
        if !used_keys.contains(&candidate) {
            return Ok(candidate);
        }
    }
    PATTERN_CHARACTERS
        .chars()
        .find(|candidate| !used_keys.contains(candidate))
        .ok_or(RecipeError::PatternExhausted)
}

fn key_info(value: &SlotValue, context: &SlotContext) -> (String, String) {
    if let Some(resolved) = context.resolve(value) {
        return (resolved.reference.full_id(), resolved.reference.id);
    }
    let (kind, uid) = match value {
        SlotValue::CustomItem { uid, .. } => ("custom_item", uid.as_str()),
        SlotValue::CustomTag { uid } => ("custom_tag", uid.as_str()),
        SlotValue::Item { .. } => ("item", ""),
        SlotValue::VanillaTag { .. } => ("vanilla_tag", ""),
    };
    (format!("{kind}:{uid}"), uid.to_string())
}

/// Assigns a pattern key to every distinct ingredient in `grid`.
pub fn assign_crafting_keys(
    grid: &[Option<SlotValue>],
    context: &SlotContext,
) -> Result<(Vec<(char, SlotValue)>, HashMap<String, char>), RecipeError> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut primary: Option<(String, usize)> = None;
    for value in grid.iter().flatten() {
        let (reverse_key, _) = key_info(value, context);
        let count = counts.entry(reverse_key.clone()).or_default();
        *count += 1;
        if primary.as_ref().is_none_or(|(_, best)| *count > *best) {
            primary = Some((reverse_key, *count));
        }
    }
    let primary_key = primary.map(|(key, _)| key);
    let mut key: Vec<(char, SlotValue)> = Vec::new();
    let mut reverse: HashMap<String, char> = HashMap::new();
    let mut used_keys: HashSet<char> = HashSet::from(['#']);
    for value in grid.iter().flatten() {
        let (reverse_key, path) = key_info(value, context);
        if reverse.contains_key(&reverse_key) {
            continue;
        }
        let key_name = if Some(&reverse_key) == primary_key.as_ref() {
            '#'
        } else {
            pick_key_name(
                &path,
                context.resolve(value).is_some_and(|r| r.is_tag),
                &used_keys,
            )?
        };
        key.push((key_name, value.clone()));
        reverse.insert(reverse_key, key_name);
        used_keys.insert(key_name);
    }
    Ok((key, reverse))
}

/// Builds the shaped pattern rows, trimmed to the used area unless exact
/// positions are kept.
pub fn build_pattern(
    grid: &[Option<SlotValue>],
    reverse: &HashMap<String, char>,
    context: &SlotContext,
    keep_whitespace: bool,
) -> Vec<String> {
    let mut rows = vec![String::new(); 3];
    for (index, value) in grid.iter().enumerate() {
        let row = &mut rows[index / 3];
        match value {
            None => row.push(' '),
            Some(value) => {
                let (reverse_key, _) = key_info(value, context);
                row.push(reverse.get(&reverse_key).copied().unwrap_or('#'));
            }
        }
    }
    if keep_whitespace {
        return rows;
    }
    trim_pattern(rows)
}

fn trim_pattern(rows: Vec<String>) -> Vec<String> {
    let mut rows = rows;
    while rows.first().is_some_and(|row| row.trim().is_empty()) {
        rows.remove(0);
    }
    while rows.last().is_some_and(|row| row.trim().is_empty()) {
        rows.pop();
    }
    if rows.is_empty() {
        return rows;
    }
    let mut min_column = usize::MAX;
    let mut max_column = 0;
    for row in &rows {
        let bytes = row.as_bytes();
        let Some(first) = bytes.iter().position(|byte| *byte != b' ') else {
            continue;
        };
        let last = bytes
            .iter()
            .rposition(|byte| *byte != b' ')
            .unwrap_or(first);
        min_column = min_column.min(first);
        max_column = max_column.max(last + 1);
    }
    if min_column >= max_column {
        return rows;
    }
    rows.iter()
        .map(|row| {
            let slice: String = row
                .chars()
                .skip(min_column)
                .take(max_column - min_column)
                .collect();
            slice
        })
        .collect()
}

fn result_value(
    state: &RecipeState,
    context: &SlotContext,
    formatter: &JavaRecipeFormatter,
) -> Result<Value, RecipeError> {
    let count = state
        .slots
        .get(&RecipeSlot::CraftingResult)
        .and_then(SlotValue::count);
    match super::resolved_slot(state, RecipeSlot::CraftingResult, context) {
        Some(resolved) if !resolved.is_tag => Ok(formatter.result(&resolved.reference, count)),
        _ => Ok(Value::Object(Map::new())),
    }
}

fn ingredient_value(
    resolved: Option<ResolvedSlot>,
    formatter: &JavaRecipeFormatter,
) -> Result<Value, RecipeError> {
    let resolved = resolved.ok_or(RecipeError::MissingResource)?;
    Ok(formatter.ingredient(&resolved.reference, resolved.is_tag))
}

/// Builds the crafting recipe JSON.
pub(super) fn build(
    state: &RecipeState,
    version: JavaVersionId,
    context: &SlotContext,
    formatter: &JavaRecipeFormatter,
) -> Result<Map<String, Value>, RecipeError> {
    let grid = grid_values(state);
    let mut output = Map::new();
    let base = if state.crafting.shapeless {
        "crafting_shapeless"
    } else {
        "crafting_shaped"
    };
    output.insert("type".to_string(), Value::String(formatter.type_name(base)));
    if supports_recipe_category(version, state.recipe_type) {
        insert_non_empty(&mut output, "category", &state.category);
    }
    insert_show_notification(
        &mut output,
        supports_show_notification(version, state.recipe_type, state.crafting.shapeless),
        state.show_notification,
    );
    if state.crafting.shapeless {
        let ingredients: Result<Vec<Value>, RecipeError> = grid
            .iter()
            .flatten()
            .map(|value| ingredient_value(context.resolve(value), formatter))
            .collect();
        output.insert("ingredients".to_string(), Value::Array(ingredients?));
    } else {
        let (keys, reverse) = assign_crafting_keys(&grid, context)?;
        let pattern = build_pattern(&grid, &reverse, context, state.crafting.keep_whitespace);
        output.insert(
            "pattern".to_string(),
            Value::Array(pattern.into_iter().map(Value::String).collect()),
        );
        let mut key_map = Map::new();
        for (key_name, value) in keys {
            let ingredient = ingredient_value(context.resolve(&value), formatter)?;
            key_map.insert(key_name.to_string(), ingredient);
        }
        output.insert("key".to_string(), Value::Object(key_map));
    }
    insert_non_empty(&mut output, "group", &state.group);
    output.insert(
        "result".to_string(),
        result_value(state, context, formatter)?,
    );
    Ok(output)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/recipe/src/engine/crafting.rs"]
mod tests;
