// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;

use axlauncher_lab_minecraft::{JavaVersionId, LATEST_JAVA_VERSION};

use crate::model::RecipeProject;
use crate::versions::convert_cooking_time;

impl RecipeProject {
    // no-trace: pure record validation before State loads or saves an editor snapshot.
    pub fn is_editable(&self) -> bool {
        if JavaVersionId::parse(&self.selected_version).is_none() {
            return false;
        }
        let mut ids = HashSet::with_capacity(self.recipes.len());
        self.recipes.iter().all(|recipe| {
            !recipe.id.is_empty() && ids.insert(&recipe.id) && recipe.cooking.experience.is_finite()
        }) && ids.contains(&self.selected_recipe_id)
    }
}

// no-trace: in-memory recipe version switch and cooking time conversion.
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
