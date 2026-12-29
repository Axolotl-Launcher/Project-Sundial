// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The saved recipe generator project document.
//!
//! The project body belongs to `axlauncher_recipe`; this module owns the
//! versioned envelope, the writer lock and atomic replacement.

use std::fs;
use std::io;
use std::path::PathBuf;

use axlauncher_recipe::RecipeProject;
use axlauncher_storage::{DataDir, Document, write_atomic};
use serde::{Deserialize, Serialize};
use thiserror::Error;

const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Envelope {
    schema_version: u32,
    project: serde_json::Value,
}

/// Why the recipe generator project could not be read or written.
#[derive(Debug, Error)]
pub enum RecipeGeneratorError {
    #[error("Could not read the recipe project at {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("The recipe project at {path} is not valid JSON: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("The recipe project at {path} uses unsupported schema {found}")]
    RefusedSchema { path: PathBuf, found: u32 },
    #[error("Could not write the recipe project at {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// Reads the saved project, migrating older recipe schemas.
pub fn load(data: &DataDir) -> Result<RecipeProject, RecipeGeneratorError> {
    let path = data.document(Document::RecipeGenerator);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(RecipeProject::default());
        }
        Err(source) => return Err(RecipeGeneratorError::Read { path, source }),
    };
    let envelope: Envelope =
        serde_json::from_slice(&bytes).map_err(|source| RecipeGeneratorError::Parse {
            path: path.clone(),
            source,
        })?;
    if envelope.schema_version != SCHEMA_VERSION {
        return Err(RecipeGeneratorError::RefusedSchema {
            path,
            found: envelope.schema_version,
        });
    }
    Ok(axlauncher_recipe::migrate_recipe_project(&envelope.project))
}

/// Replaces the saved project under the document lock.
pub fn save(data: &DataDir, project: &RecipeProject) -> Result<(), RecipeGeneratorError> {
    let path = data.document(Document::RecipeGenerator);
    let failure = |source| RecipeGeneratorError::Write {
        path: path.clone(),
        source,
    };
    let _lock = data
        .lock_document(Document::RecipeGenerator)
        .map_err(|error| failure(error.into()))?;
    let project =
        serde_json::to_value(project).map_err(|error| failure(io::Error::other(error)))?;
    let envelope = Envelope {
        schema_version: SCHEMA_VERSION,
        project,
    };
    let bytes =
        serde_json::to_vec_pretty(&envelope).map_err(|error| failure(io::Error::other(error)))?;
    write_atomic(&path, &bytes).map_err(failure)
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/state/src/recipe_generator.rs"]
mod tests;
