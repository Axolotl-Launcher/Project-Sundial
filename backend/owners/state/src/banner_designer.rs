// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::document::{read_lab_document, write_lab_document};
use axlauncher_banner::{BannerDesign, BannerExportFormat, BannerGameVersion};
use axlauncher_storage::{DataDir, Document};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{io, path::PathBuf};
use thiserror::Error;

const SCHEMA_VERSION: u32 = 1;
pub const RECENT_LIMIT: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentBanner {
    pub id: String,
    pub saved_at: u64,
    pub design: BannerDesign,
}

impl RecentBanner {
    // no-trace: in-memory construction of one normalized history entry.
    pub fn new(id: String, saved_at: u64, mut design: BannerDesign) -> Self {
        design.clamp_layers();
        Self {
            id,
            saved_at,
            design,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPreference {
    pub format: BannerExportFormat,
    pub version: BannerGameVersion,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BannerDesignerState {
    pub recent: Vec<RecentBanner>,
    pub export: Option<ExportPreference>,
}

impl BannerDesignerState {
    // no-trace: in-memory banner designer state edit; no I/O or span context.
    pub fn normalize(&mut self) {
        self.recent.truncate(RECENT_LIMIT);
        for record in &mut self.recent {
            record.design.clamp_layers();
        }
    }

    // no-trace: in-memory recent design list update; no I/O or span context.
    pub fn record_recent(&mut self, id: String, saved_at: u64, design: BannerDesign) {
        let record = RecentBanner::new(id, saved_at, design);
        self.recent.retain(|entry| entry.design != record.design);
        self.recent.insert(0, record);
        self.recent.truncate(RECENT_LIMIT);
    }

    // no-trace: in-memory recent design list update; no I/O or span context.
    pub fn remove_recent(&mut self, id: &str) {
        self.recent.retain(|record| record.id != id);
    }

    // no-trace: in-memory recent design list update; no I/O or span context.
    pub fn clear_recent(&mut self) {
        self.recent.clear();
    }

    // no-trace: in-memory export preference update; no I/O or span context.
    pub fn set_export(&mut self, preference: ExportPreference) {
        self.export = Some(preference);
    }
}

#[derive(Serialize, Deserialize)]
struct StoredExport {
    #[serde(flatten)]
    preference: ExportPreference,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct StateDocument {
    schema_version: u32,
    #[serde(default)]
    recent: Vec<Value>,
    #[serde(default)]
    export: Option<StoredExport>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl StateDocument {
    fn state(&self) -> serde_json::Result<BannerDesignerState> {
        let recent = self
            .recent
            .iter()
            .map(RecentBanner::deserialize)
            .collect::<Result<_, _>>()?;
        let mut state = BannerDesignerState {
            recent,
            export: self.export.as_ref().map(|stored| stored.preference),
        };
        state.normalize();
        Ok(state)
    }

    fn encode(
        mut self,
        previous: Vec<RecentBanner>,
        state: &BannerDesignerState,
    ) -> serde_json::Result<Vec<u8>> {
        let mut saved: Vec<_> = previous
            .into_iter()
            .zip(std::mem::take(&mut self.recent))
            .collect();
        for entry in &state.recent {
            let value = match saved.iter().position(|(old, _)| old == entry) {
                Some(index) => saved.swap_remove(index).1,
                None => serde_json::to_value(entry)?,
            };
            self.recent.push(value);
        }
        let extra = self
            .export
            .take()
            .map(|stored| stored.extra)
            .unwrap_or_default();
        self.export = state
            .export
            .map(|preference| StoredExport { preference, extra });
        serde_json::to_vec_pretty(&self)
    }
}

#[derive(Debug, Error)]
pub enum BannerDesignerError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot parse {path}: {source}")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("cannot write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error("{path} uses unsupported banner designer schema {found}")]
    RefusedSchema { path: PathBuf, found: u32 },
}

// no-trace: synchronous banner designer document read; bounded file IO without a business operation span.
pub fn load(data: &DataDir) -> Result<BannerDesignerState, BannerDesignerError> {
    let _guard =
        axlauncher_storage::lock_history(data, Document::BannerDesigner).map_err(|source| {
            BannerDesignerError::Read {
                path: data.document(Document::BannerDesigner),
                source,
            }
        })?;
    Ok(read_state(data)?.1)
}

// no-trace: bounded local state document decode within a synchronous read or locked edit.
fn read_state(data: &DataDir) -> Result<(StateDocument, BannerDesignerState), BannerDesignerError> {
    let path = data.document(Document::BannerDesigner);
    let bytes = match read_lab_document(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let document = StateDocument {
                schema_version: SCHEMA_VERSION,
                recent: Vec::new(),
                export: None,
                extra: Map::new(),
            };
            return Ok((document, BannerDesignerState::default()));
        }
        Err(source) => return Err(BannerDesignerError::Read { path, source }),
    };
    let document: StateDocument =
        serde_json::from_slice(&bytes).map_err(|source| BannerDesignerError::Parse {
            path: path.clone(),
            source,
        })?;
    if document.schema_version != SCHEMA_VERSION {
        return Err(BannerDesignerError::RefusedSchema {
            path,
            found: document.schema_version,
        });
    }
    let state = document
        .state()
        .map_err(|source| BannerDesignerError::Parse { path, source })?;
    Ok((document, state))
}

// no-trace: synchronous banner designer document edit; bounded atomic write without a business operation span.
pub fn update<T>(
    data: &DataDir,
    edit: impl FnOnce(&mut BannerDesignerState) -> T,
) -> Result<(T, BannerDesignerState), BannerDesignerError> {
    let path = data.document(Document::BannerDesigner);
    let failure = |source| BannerDesignerError::Write {
        path: path.clone(),
        source,
    };
    let _lock =
        axlauncher_storage::lock_history(data, Document::BannerDesigner).map_err(failure)?;
    let (document, mut state) = read_state(data)?;
    let previous = state.recent.clone();
    let result = edit(&mut state);
    state.normalize();
    let bytes = document
        .encode(previous, &state)
        .map_err(|error| failure(io::Error::other(error)))?;
    write_lab_document(&path, &bytes).map_err(failure)?;
    Ok((result, state))
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/state/src/banner_designer.rs"]
mod tests;
