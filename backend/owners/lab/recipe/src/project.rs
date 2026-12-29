// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Project defaults, migration of older schemas and version switching.

use axlauncher_lab_minecraft::{JavaVersionId, LATEST_JAVA_VERSION};
use serde_json::Value;

use crate::model::{
    CustomItem, CustomTag, PROJECT_VERSION, RecipeProject, RecipeState, RecipeType,
};
use crate::versions::convert_cooking_time;

fn parse_recipe_type(value: &Value) -> Option<RecipeType> {
    let name = value.as_str()?;
    serde_json::from_value::<RecipeType>(Value::String(name.to_string())).ok()
}

fn migrate_recipe(value: &Value) -> Option<RecipeState> {
    let object = value.as_object()?;
    let recipe_type = parse_recipe_type(object.get("recipeType")?)?;
    let mut candidate = object.clone();
    let id = candidate
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string);
    match id {
        Some(id) => {
            candidate.insert("id".to_string(), Value::String(id));
        }
        None => {
            candidate.insert(
                "id".to_string(),
                Value::String(RecipeState::new(recipe_type).id),
            );
        }
    }
    if let Ok(recipe) = serde_json::from_value::<RecipeState>(Value::Object(candidate)) {
        return Some(recipe);
    }
    let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
    let mut fallback = RecipeState::new(recipe_type);
    if !id.is_empty() {
        fallback.id = id.to_string();
    }
    Some(fallback)
}

fn migrate_list<T: serde::de::DeserializeOwned>(value: Option<&Value>) -> Vec<T> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| serde_json::from_value::<T>(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Reads a schema 1 or 2 project without changing the game version or recipe types.
pub fn migrate_recipe_project(value: &Value) -> RecipeProject {
    let Some(object) = value.as_object() else {
        return RecipeProject::default();
    };
    let Some(raw_recipes) = object.get("recipes").and_then(Value::as_array) else {
        return RecipeProject::default();
    };
    let mut recipes: Vec<RecipeState> = raw_recipes.iter().filter_map(migrate_recipe).collect();
    if recipes.is_empty() {
        recipes.push(RecipeState::new(RecipeType::Crafting));
    }
    let selected_version = object
        .get("selectedVersion")
        .and_then(Value::as_str)
        .and_then(JavaVersionId::parse)
        .unwrap_or(LATEST_JAVA_VERSION)
        .as_str()
        .to_string();
    let selected_recipe_id = object
        .get("selectedRecipeId")
        .and_then(Value::as_str)
        .filter(|id| recipes.iter().any(|recipe| recipe.id == *id))
        .map(str::to_string)
        .unwrap_or_else(|| recipes[0].id.clone());
    RecipeProject {
        version: PROJECT_VERSION,
        selected_version,
        selected_recipe_id,
        recipes,
        custom_items: migrate_list::<CustomItem>(object.get("customItems")),
        custom_tags: migrate_list::<CustomTag>(object.get("customTags")),
    }
}

/// Parses saved project bytes; malformed documents fall back to a default project.
pub fn parse_recipe_project(bytes: &[u8]) -> RecipeProject {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(value) => migrate_recipe_project(&value),
        Err(_) => RecipeProject::default(),
    }
}

/// Serializes a project as pretty JSON.
pub fn serialize_recipe_project(project: &RecipeProject) -> Result<String, String> {
    serde_json::to_string_pretty(project).map_err(|error| error.to_string())
}

/// Switches the selected game version and converts explicit cooking times.
pub fn switch_project_version(project: &mut RecipeProject, version: JavaVersionId) {
    let previous = JavaVersionId::parse(&project.selected_version).unwrap_or(LATEST_JAVA_VERSION);
    if previous == version {
        project.selected_version = version.as_str().to_string();
        return;
    }
    for recipe in &mut project.recipes {
        recipe.cooking.time =
            convert_cooking_time(recipe.cooking.time, recipe.recipe_type, previous, version);
    }
    project.selected_version = version.as_str().to_string();
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/recipe/src/project.rs"]
mod tests;
