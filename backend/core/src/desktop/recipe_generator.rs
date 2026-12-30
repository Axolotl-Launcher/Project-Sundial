// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::data::DataRoot;
pub use axlauncher_state::recipe_generator::RecipeGeneratorError;

// no-trace: blocking facade over the State document owner; callers own operation tracing.
pub fn load(root: &DataRoot) -> Result<axlauncher_recipe::RecipeProject, RecipeGeneratorError> {
    axlauncher_state::recipe_generator::load(&root.0)
}

// no-trace: blocking facade over the State document owner; callers own operation tracing.
pub fn save(
    root: &DataRoot,
    project: &axlauncher_recipe::RecipeProject,
) -> Result<(), RecipeGeneratorError> {
    axlauncher_state::recipe_generator::save(&root.0, project)
}

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/desktop_recipe_generator.rs"]
mod tests;
