// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::document::{read_lab_document, write_lab_document};
use axlauncher_recipe::{PROJECT_VERSION, RecipeProject};
use axlauncher_storage::{DataDir, Document, lock_history};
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

#[derive(Deserialize)]
struct ProjectHeader {
    version: u32,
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
    #[error("The recipe project at {path} cannot be edited")]
    InvalidProject { path: PathBuf },
    #[error("Could not write the recipe project at {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[derive(Default)]
struct Extras {
    project: BTreeMap<String, serde_json::Value>,
    document: serde_json::Map<String, serde_json::Value>,
}

fn document_version(path: &Path, envelope: &Envelope) -> Result<(), RecipeGeneratorError> {
    if envelope.schema_version != SCHEMA_VERSION {
        return Err(RecipeGeneratorError::RefusedSchema {
            path: path.to_path_buf(),
            found: envelope.schema_version,
        });
    }
    let header = ProjectHeader::deserialize(&envelope.project).map_err(|source| {
        RecipeGeneratorError::Parse {
            path: path.to_path_buf(),
            source,
        }
    })?;
    if header.version != PROJECT_VERSION {
        return Err(RecipeGeneratorError::RefusedSchema {
            path: path.to_path_buf(),
            found: header.version,
        });
    }
    Ok(())
}

// no-trace: blocking State document persistence; callers own operation tracing.
pub fn load(data: &DataDir) -> Result<RecipeProject, RecipeGeneratorError> {
    let path = data.document(Document::RecipeGenerator);
    let _guard = lock_history(data, Document::RecipeGenerator).map_err(|source| {
        RecipeGeneratorError::Read {
            path: path.clone(),
            source,
        }
    })?;
    let bytes = match read_lab_document(&path) {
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
    document_version(&path, &envelope)?;
    let project: RecipeProject =
        serde_json::from_value(envelope.project).map_err(|source| RecipeGeneratorError::Parse {
            path: path.clone(),
            source,
        })?;
    if !project.is_editable() {
        return Err(RecipeGeneratorError::InvalidProject { path });
    }
    Ok(project)
}

fn preserved_extras(path: &Path) -> Result<Extras, RecipeGeneratorError> {
    let bytes = match read_lab_document(path) {
        Ok(bytes) => bytes,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            return Ok(Extras::default());
        }
        Err(source) => {
            return Err(RecipeGeneratorError::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let Ok(envelope) = serde_json::from_slice::<Envelope>(&bytes) else {
        return Ok(Extras::default());
    };
    if envelope.schema_version != SCHEMA_VERSION {
        return Err(RecipeGeneratorError::RefusedSchema {
            path: path.to_path_buf(),
            found: envelope.schema_version,
        });
    }
    let Ok(header) = ProjectHeader::deserialize(&envelope.project) else {
        return Ok(Extras::default());
    };
    if header.version > PROJECT_VERSION {
        return Err(RecipeGeneratorError::RefusedSchema {
            path: path.to_path_buf(),
            found: header.version,
        });
    }
    if header.version != PROJECT_VERSION {
        return Ok(Extras::default());
    }
    let project = serde_json::from_value::<RecipeProject>(envelope.project).ok();
    Ok(Extras {
        project: project.map(|project| project.extra).unwrap_or_default(),
        document: envelope.extra,
    })
}

// no-trace: blocking State document persistence; callers own operation tracing.
pub fn save(data: &DataDir, project: &RecipeProject) -> Result<(), RecipeGeneratorError> {
    let path = data.document(Document::RecipeGenerator);
    let failure = |source| RecipeGeneratorError::Write {
        path: path.clone(),
        source,
    };
    let _lock = lock_history(data, Document::RecipeGenerator).map_err(failure)?;
    if project.version != PROJECT_VERSION {
        return Err(RecipeGeneratorError::RefusedSchema {
            path,
            found: project.version,
        });
    }
    if !project.is_editable() {
        return Err(failure(io::ErrorKind::InvalidInput.into()));
    }
    let extras = preserved_extras(&path)?;
    let mut project =
        serde_json::to_value(project).map_err(|error| failure(io::Error::other(error)))?;
    let fields = project
        .as_object_mut()
        .ok_or_else(|| failure(io::ErrorKind::InvalidData.into()))?;
    fields.extend(extras.project);
    let envelope = Envelope {
        schema_version: SCHEMA_VERSION,
        project,
        extra: extras.document,
    };
    let bytes =
        serde_json::to_vec_pretty(&envelope).map_err(|error| failure(io::Error::other(error)))?;
    write_lab_document(&path, &bytes).map_err(failure)
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/state/src/recipe_generator.rs"]
mod tests;
