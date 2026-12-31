// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::data::{DataRoot, observe_storage, write_export};
use axlauncher_observability::{OperationGuard, TraceContext};
pub use axlauncher_state::recipe_generator::RecipeGeneratorError;

pub fn load(root: &DataRoot) -> Result<axlauncher_recipe::RecipeProject, RecipeGeneratorError> {
    observe_storage(
        OperationGuard::new("recipe.load", TraceContext::root()),
        || axlauncher_state::recipe_generator::load(&root.0),
    )
}

pub fn save(
    root: &DataRoot,
    project: &axlauncher_recipe::RecipeProject,
) -> Result<(), RecipeGeneratorError> {
    observe_storage(
        OperationGuard::new("recipe.save", TraceContext::root()),
        || axlauncher_state::recipe_generator::save(&root.0, project),
    )
}

pub fn save_export(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    write_export(
        OperationGuard::new("recipe.save_export", TraceContext::root()),
        path,
        bytes,
    )
}

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/lab/recipe_generator.rs"]
mod tests;
