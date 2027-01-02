// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io;
use std::path::PathBuf;

use axlauncher_storage::{DataDir, Document, write_atomic};
use serde::{Deserialize, Serialize};
use thiserror::Error;

const SCHEMA_VERSION: u32 = 1;
pub const HISTORY_LIMIT: usize = 30;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedSource {
    #[default]
    Manual,
    Random,
    World,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedMarker {
    pub name: String,
    pub color: u32,
    pub dimension: i8,
    pub x: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Completed {
    pub feature: u32,
    pub x: i32,
    pub z: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedEntry {
    pub seed: String,
    pub version: String,
    #[serde(default)]
    pub source: SeedSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub markers: Vec<SavedMarker>,
    #[serde(default)]
    pub completed: Vec<Completed>,
    #[serde(default)]
    pub mined: Vec<[i32; 4]>,
}

impl SeedEntry {
    pub fn new(seed: String, version: String, source: SeedSource) -> Self {
        Self {
            seed,
            version,
            source,
            label: None,
            markers: Vec::new(),
            completed: Vec::new(),
            mined: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeedHistory {
    pub entries: Vec<SeedEntry>,
}

impl SeedHistory {
    pub fn visit(&mut self, mut entry: SeedEntry) {
        if let Some(index) = self.entries.iter().position(|old| old.seed == entry.seed) {
            let old = self.entries.remove(index);
            entry.markers = old.markers;
            entry.completed = old.completed;
            entry.mined = old.mined;
            entry.label = entry.label.or(old.label);
        }
        self.entries.insert(0, entry);
        self.entries.truncate(HISTORY_LIMIT);
    }

    pub fn entry_mut(&mut self, seed: &str) -> Option<&mut SeedEntry> {
        self.entries.iter_mut().find(|entry| entry.seed == seed)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct HistoryDocument {
    schema_version: u32,
    #[serde(flatten)]
    history: SeedHistory,
}

#[derive(Debug, Error)]
pub enum SeedHistoryError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot parse {path}: {source}")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("cannot write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error("{path} uses unsupported seed map schema {found}")]
    RefusedSchema { path: PathBuf, found: u32 },
}

// no-trace: The Lab history operation covers this locked seed document read.
pub fn load(data: &DataDir) -> Result<SeedHistory, SeedHistoryError> {
    let _guard = axlauncher_storage::lock_history(data, Document::SeedMap).map_err(|source| {
        SeedHistoryError::Read {
            path: data.document(Document::SeedMap),
            source,
        }
    })?;
    read_history(data)
}

fn read_history(data: &DataDir) -> Result<SeedHistory, SeedHistoryError> {
    let path = data.document(Document::SeedMap);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(SeedHistory::default()),
        Err(source) => return Err(SeedHistoryError::Read { path, source }),
    };
    let document: HistoryDocument =
        serde_json::from_slice(&bytes).map_err(|source| SeedHistoryError::Parse {
            path: path.clone(),
            source,
        })?;
    if document.schema_version != SCHEMA_VERSION {
        return Err(SeedHistoryError::RefusedSchema {
            path,
            found: document.schema_version,
        });
    }
    Ok(document.history)
}

// no-trace: Seed history edits run inside the Lab operation and storage write span.
pub fn update<T>(
    data: &DataDir,
    edit: impl FnOnce(&mut SeedHistory) -> T,
) -> Result<(T, SeedHistory), SeedHistoryError> {
    let path = data.document(Document::SeedMap);
    let failure = |source| SeedHistoryError::Write {
        path: path.clone(),
        source,
    };
    let _lock = axlauncher_storage::lock_history(data, Document::SeedMap).map_err(failure)?;
    let mut history = read_history(data)?;
    let result = edit(&mut history);
    let document = HistoryDocument {
        schema_version: SCHEMA_VERSION,
        history,
    };
    let bytes =
        serde_json::to_vec_pretty(&document).map_err(|error| failure(io::Error::other(error)))?;
    write_atomic(&path, &bytes).map_err(failure)?;
    Ok((result, document.history))
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/state/src/seed_map.rs"]
mod tests;
