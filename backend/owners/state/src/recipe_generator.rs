// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;
use std::path::PathBuf;

use crate::document::{read_lab_document, write_lab_document};
use axlauncher_recipe::{PROJECT_VERSION, RecipeProject};
use axlauncher_storage::{DataDir, Document};
use serde::{Deserialize, Serialize};
use thiserror::Error;

const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Envelope {
    schema_version: u32,
    project: serde_json::Value,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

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

// no-trace: blocking State document persistence; callers own operation tracing.
pub fn load(data: &DataDir) -> Result<RecipeProject, RecipeGeneratorError> {
    read_project(data).map(|(project, _)| project)
}

fn read_project(
    data: &DataDir,
) -> Result<(RecipeProject, serde_json::Map<String, serde_json::Value>), RecipeGeneratorError> {
    let path = data.document(Document::RecipeGenerator);
    let bytes = match read_lab_document(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((RecipeProject::default(), serde_json::Map::new()));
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
    #[derive(Deserialize)]
    struct ProjectHeader {
        version: u32,
    }
    let header = ProjectHeader::deserialize(&envelope.project).map_err(|source| {
        RecipeGeneratorError::Parse {
            path: path.clone(),
            source,
        }
    })?;
    if header.version != PROJECT_VERSION {
        return Err(RecipeGeneratorError::RefusedSchema {
            path,
            found: header.version,
        });
    }
    let project: RecipeProject =
        serde_json::from_value(envelope.project).map_err(|source| RecipeGeneratorError::Parse {
            path: path.clone(),
            source,
        })?;
    if !project.is_editable() {
        return Err(RecipeGeneratorError::Read {
            path,
            source: io::ErrorKind::InvalidData.into(),
        });
    }
    Ok((project, envelope.extra))
}

// no-trace: blocking State document persistence; callers own operation tracing.
pub fn save(data: &DataDir, project: &RecipeProject) -> Result<(), RecipeGeneratorError> {
    let path = data.document(Document::RecipeGenerator);
    let failure = |source| RecipeGeneratorError::Write {
        path: path.clone(),
        source,
    };
    let _lock = data
        .lock_document(Document::RecipeGenerator)
        .map_err(|error| failure(error.into()))?;
    if project.version != PROJECT_VERSION {
        return Err(RecipeGeneratorError::RefusedSchema {
            path,
            found: project.version,
        });
    }
    if !project.is_editable() {
        return Err(failure(io::ErrorKind::InvalidInput.into()));
    }
    let (stored, extra) = read_project(data)?;
    let mut project =
        serde_json::to_value(project).map_err(|error| failure(io::Error::other(error)))?;
    let fields = project
        .as_object_mut()
        .ok_or_else(|| failure(io::ErrorKind::InvalidData.into()))?;
    fields.extend(stored.extra);
    let envelope = Envelope {
        schema_version: SCHEMA_VERSION,
        project,
        extra,
    };
    let bytes =
        serde_json::to_vec_pretty(&envelope).map_err(|error| failure(io::Error::other(error)))?;
    write_lab_document(&path, &bytes).map_err(failure)
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/state/src/recipe_generator.rs"]
mod tests;
