// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Banner designer: recently edited designs and the last export preference.

use axlauncher_banner::{BannerDesign, BannerExportFormat, BannerGameVersion};
use axlauncher_storage::{DataDir, Document, write_atomic};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};
use thiserror::Error;

const SCHEMA_VERSION: u32 = 1;
/// The recent list keeps this many designs; the oldest entry leaves first.
pub const RECENT_LIMIT: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentBanner {
    pub id: String,
    /// Milliseconds since the Unix epoch when the design was last edited.
    pub saved_at: u64,
    pub design: BannerDesign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPreference {
    pub format: BannerExportFormat,
    pub version: BannerGameVersion,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BannerDesignerState {
    pub recent: Vec<RecentBanner>,
    pub export: Option<ExportPreference>,
}

impl BannerDesignerState {
    /// Drops entries past the document limits: the recent cap and the six-layer limit.
    // no-trace: in-memory banner designer state edit; no I/O or span context.
    pub fn normalize(&mut self) {
        self.recent.truncate(RECENT_LIMIT);
        for record in &mut self.recent {
            record.design.clamp_layers();
        }
    }

    /// Puts `design` at the top of the list, replacing an identical banner if there is one.
    // no-trace: in-memory recent design list update; no I/O or span context.
    pub fn record_recent(&mut self, id: String, saved_at: u64, mut design: BannerDesign) {
        design.clamp_layers();
        self.recent.retain(|entry| entry.design != design);
        self.recent.insert(
            0,
            RecentBanner {
                id,
                saved_at,
                design,
            },
        );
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
struct StateDocument {
    schema_version: u32,
    #[serde(default)]
    recent: Vec<RecentBanner>,
    #[serde(default)]
    export: Option<ExportPreference>,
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

/// Reads the banner designer document; a missing document is an empty state.
// no-trace: synchronous banner designer document read; bounded file IO without a business operation span.
pub fn load(data: &DataDir) -> Result<BannerDesignerState, BannerDesignerError> {
    let path = data.document(Document::BannerDesigner);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(BannerDesignerState::default());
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
    let mut state = BannerDesignerState {
        recent: document.recent,
        export: document.export,
    };
    state.normalize();
    Ok(state)
}

/// Edits the latest document under the document lock and publishes it atomically.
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
    let _lock = data
        .lock_document(Document::BannerDesigner)
        .map_err(|error| failure(error.into()))?;
    let mut state = load(data)?;
    let result = edit(&mut state);
    state.normalize();
    let document = StateDocument {
        schema_version: SCHEMA_VERSION,
        recent: state.recent.clone(),
        export: state.export,
    };
    let bytes =
        serde_json::to_vec_pretty(&document).map_err(|error| failure(io::Error::other(error)))?;
    write_atomic(&path, &bytes).map_err(failure)?;
    Ok((result, state))
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/state/src/banner_designer.rs"]
mod tests;
