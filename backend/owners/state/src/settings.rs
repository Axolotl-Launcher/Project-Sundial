// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use axlauncher_storage::{DataDir, Document, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::document::Schema;

mod update;

pub use super::settings_data::{
    AccentPreferences, DownloadSource, LauncherLanguage, NavigationPosition, NavigationPreferences,
    SettingsChange, SettingsData, SourcePreference, ThemeChoice,
};
pub use axlauncher_mode::MotionPreference;

pub use update::{SettingsWrite, save_settings, try_update_settings, update_settings};

mod error;
pub use super::minecraft_root::MinecraftRoot;
pub use error::SettingsError;

pub const SETTINGS_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SettingsDocument {
    schema_version: u32,
    data: SettingsData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsOrigin {
    Created,
    Stored,
    Quarantined { path: PathBuf },
    ReadOnlyOtherSchema { found: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedSettings {
    pub data: SettingsData,
    pub origin: SettingsOrigin,
}

// no-trace: Desktop bootstrap and settings commands own the observation for this locked document read.
pub fn load_settings(paths: &DataDir) -> Result<LoadedSettings, SettingsError> {
    let _guard = lock_settings(paths)?;
    let path = paths.document(Document::Settings);

    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let data = SettingsData::default();
            write_settings(&path, &data)?;
            return Ok(LoadedSettings {
                data,
                origin: SettingsOrigin::Created,
            });
        }
        Err(source) => return Err(SettingsError::Read { path, source }),
    };

    match decode_settings(&path, &bytes) {
        Ok((data, _)) => Ok(LoadedSettings {
            data,
            origin: SettingsOrigin::Stored,
        }),
        Err(SettingsError::RefusedSchema { found, .. }) => Ok(LoadedSettings {
            data: SettingsData::default(),
            origin: SettingsOrigin::ReadOnlyOtherSchema { found },
        }),
        Err(SettingsError::RefusedUnreadable { .. }) => quarantine(path, paths),
        Err(error) => Err(error),
    }
}

#[derive(Deserialize, Serialize)]
struct RawSettings {
    schema_version: u32,
    data: Map<String, Value>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[axlauncher_attributes::compat_scope]
fn decode_settings(
    path: &Path,
    bytes: &[u8],
) -> Result<(SettingsData, RawSettings), SettingsError> {
    let unreadable = || SettingsError::RefusedUnreadable {
        path: path.to_owned(),
    };
    let schema: Schema = serde_json::from_slice(bytes).map_err(|_| unreadable())?;
    let parse = || serde_json::from_slice::<RawSettings>(bytes).map_err(|_| unreadable());
    let document = match schema.schema_version {
        SETTINGS_SCHEMA_VERSION => parse()?,
        #[compat(
            reason = "Read schema 1 launcher settings including the retired download limit key",
            remove_when = "The launcher no longer supports upgrading schema 1 settings"
        )]
        1 => {
            let mut document = parse()?;
            if let Some(previous) = document.data.remove("max_concurrent_downloads") {
                document
                    .data
                    .entry("download_connections")
                    .or_insert(previous);
            }
            document
        }
        found => {
            return Err(SettingsError::RefusedSchema {
                path: path.to_owned(),
                found,
            });
        }
    };
    let data =
        serde_json::from_value(Value::Object(document.data.clone())).map_err(|_| unreadable())?;
    Ok((data, document))
}

fn quarantine(path: PathBuf, paths: &DataDir) -> Result<LoadedSettings, SettingsError> {
    let invalid = (0..)
        .map(|index| paths.settings_quarantine(index))
        .find(|candidate| !candidate.exists())
        .ok_or_else(|| SettingsError::Quarantine {
            path: path.clone(),
            source: io::Error::new(io::ErrorKind::AlreadyExists, "no free quarantine path"),
        })?;
    fs::rename(&path, &invalid).map_err(|source| SettingsError::Quarantine {
        path: path.clone(),
        source,
    })?;

    let data = SettingsData::default();
    write_settings(&path, &data)?;
    Ok(LoadedSettings {
        data,
        origin: SettingsOrigin::Quarantined { path: invalid },
    })
}

fn write_settings(path: &Path, data: &SettingsData) -> Result<(), SettingsError> {
    let document = SettingsDocument {
        schema_version: SETTINGS_SCHEMA_VERSION,
        data: data.clone(),
    };
    write_document(path, &document)
}

fn write_document(path: &Path, document: &impl Serialize) -> Result<(), SettingsError> {
    let bytes = serde_json::to_vec_pretty(document).expect("settings document serializes");
    write_atomic(path, &bytes).map_err(|source| SettingsError::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn lock_settings(paths: &DataDir) -> Result<fs::File, SettingsError> {
    paths.lock_document(Document::Settings).map_err(|error| {
        let (path, source) = error.into_parts();
        SettingsError::Write { path, source }
    })
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/state/src/settings.rs"]
mod tests;
