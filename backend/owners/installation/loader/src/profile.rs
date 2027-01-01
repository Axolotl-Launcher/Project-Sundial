// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, HashSet};

use axlauncher_domain::minecraft_version::{DataEntry, LaunchProfile, Library, Processor};
use axlauncher_spi::{LoaderError, LoaderKind};
use serde::Deserialize;

mod publication;
pub use publication::native_version_document;

// no-trace: parses a launch profile document; installation owns the operation span.
pub(crate) fn launch(kind: LoaderKind, bytes: &[u8]) -> Result<LaunchProfile, LoaderError> {
    serde_json::from_slice(bytes).map_err(|error| malformed(kind, error))
}

#[derive(Deserialize)]
pub(super) struct InstallerRecipe {
    #[serde(default)]
    processors: Vec<Processor>,
    #[serde(default)]
    libraries: Vec<Library>,
    #[serde(default)]
    data: BTreeMap<String, DataEntry>,
}

pub(super) fn apply_recipe(
    kind: LoaderKind,
    launch: &mut LaunchProfile,
    recipe: serde_json::Value,
) -> Result<(), LoaderError> {
    let recipe: InstallerRecipe =
        serde_json::from_value(recipe).map_err(|error| malformed(kind, error))?;
    if !recipe.processors.is_empty() {
        launch.processors = recipe.processors;
    }
    launch.data.extend(recipe.data);
    let named: HashSet<_> = launch
        .libraries
        .iter()
        .map(|library| library.name.clone())
        .collect();
    launch
        .libraries
        .extend(recipe.libraries.into_iter().filter_map(|mut tool| {
            if named.contains(&tool.name) {
                return None;
            }
            tool.include_in_classpath = false;
            Some(tool)
        }));
    Ok(())
}

fn malformed(loader: LoaderKind, error: serde_json::Error) -> LoaderError {
    LoaderError::Malformed {
        loader,
        reason: format!("an invalid launch profile: {error}"),
    }
}
