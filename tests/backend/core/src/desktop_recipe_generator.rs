// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_recipe::{RecipeState, RecipeType};
use axlauncher_storage::DataDir;

fn data_root(directory: &tempfile::TempDir) -> Result<DataRoot, String> {
    DataDir::isolated(directory.path())
        .map(Into::into)
        .map_err(|error| error.to_string())
}

#[test]
fn project_round_trips_through_the_desktop_facade() -> Result<(), String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let root = data_root(&directory)?;
    let mut project = load(&root).map_err(|error| error.to_string())?;
    project.recipes.push(RecipeState::new(RecipeType::Smelting));
    save(&root, &project).map_err(|error| error.to_string())?;
    let loaded = load(&root).map_err(|error| error.to_string())?;
    assert_eq!(loaded, project);
    Ok(())
}
