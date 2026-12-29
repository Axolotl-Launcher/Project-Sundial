// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recipe generator projects persist through the State owner's document API.

use super::data::DataRoot;
pub use axlauncher_state::recipe_generator::RecipeGeneratorError;

/// Blocking read; call from a background task. A missing document yields the
/// default project.
pub fn load(root: &DataRoot) -> Result<axlauncher_recipe::RecipeProject, RecipeGeneratorError> {
    axlauncher_state::recipe_generator::load(&root.0)
}

/// Blocking locked write; call from a background task.
pub fn save(
    root: &DataRoot,
    project: &axlauncher_recipe::RecipeProject,
) -> Result<(), RecipeGeneratorError> {
    axlauncher_state::recipe_generator::save(&root.0, project)
}

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/desktop_recipe_generator.rs"]
mod tests;
