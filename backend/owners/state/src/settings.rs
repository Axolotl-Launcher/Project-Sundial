// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use axlauncher_storage::{DataDir, Document, write_atomic};
use serde_json::Value;

mod update;

pub use super::settings_data::{
    AccentEdit, AccentPreferences, DownloadSource, HomeEdit, LauncherLanguage, NavigationEdit,
    NavigationPosition, NavigationPreferences, SettingsChange, SettingsData, SourcePreference,
    ThemeChoice,
};
pub use axlauncher_mode::MotionPreference;

pub use update::{SettingsWrite, save_settings, try_update_settings, update_settings};

mod error;
pub use super::minecraft_root::MinecraftRoot;
pub use error::SettingsError;

use super::settings_patch::Patch;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsOrigin {
    Created,
    Stored,
    Quarantined { path: PathBuf },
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

    let mut data = configured_settings(paths)?;
    let origin = match read_patch(&path) {
        Ok(Some(patch)) => {
            data.overlay(&patch, true);
            SettingsOrigin::Stored
        }
        Ok(None) => SettingsOrigin::Created,
        Err(SettingsError::RefusedUnreadable { .. }) => quarantine(&path, paths)?,
        Err(error) => return Err(error),
    };
    if origin != SettingsOrigin::Stored {
        write_document(&path, &Patch::new())?;
    }
    Ok(LoadedSettings { data, origin })
}

fn configured_settings(paths: &DataDir) -> Result<SettingsData, SettingsError> {
    let mut data = SettingsData::default();
    if let Some(config) = read_patch(&paths.document(Document::SettingsConfig))? {
        data.overlay(&config, false);
    }
    Ok(data)
}

fn read_patch(path: &Path) -> Result<Option<Patch>, SettingsError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(SettingsError::Read {
                path: path.to_owned(),
                source,
            });
        }
    };
    let mut patch: Patch =
        serde_json::from_slice(&bytes).map_err(|_| SettingsError::RefusedUnreadable {
            path: path.to_owned(),
        })?;
    normalize_keys(&mut patch);
    Ok(Some(patch))
}

fn normalize_keys(patch: &mut Patch) {
    unpack_settings(patch);
    patch.remove("schema_version");
    patch.remove("schema");
    patch.remove("$schema");
}

#[axlauncher_attributes::compat(
    reason = "Import wrapped launcher preferences and the original download limit without pinning generated defaults",
    remove_when = "All supported installations write sparse launcher settings"
)]
fn unpack_settings(patch: &mut Patch) {
    let Some(version) = patch.get("schema_version").and_then(Value::as_u64) else {
        return;
    };
    let Some(Value::Object(data)) = patch.get_mut("data") else {
        return;
    };
    let mut data = std::mem::take(data);
    patch.remove("data");
    if version == 1
        && let Some(previous) = data.remove("max_concurrent_downloads")
    {
        data.entry("download_connections").or_insert(previous);
    }
    if matches!(version, 1 | 2) {
        remove_generated_defaults(&mut data);
    }
    patch.extend(data);
}

fn remove_generated_defaults(data: &mut Patch) {
    let generated = serde_json::json!({
        "theme":"dark", "launcher_language":"en-US", "motion_preference":"system",
        "memory":{"mode":"automatic"}, "download_connections":256,
        "minecraft_metadata_source":"auto", "minecraft_file_source":"auto",
        "maven_central_source":"auto", "content_file_source":"auto",
        "use_fallen_proxy":false, "use_doh":true,
        "navigation":{"position":"top", "show_labels":true},
        "accent":{"rgb":[218,37,118],"atmosphere":false},
        "home":{
            "challenge":0, "servers":{},
            "widgets":[
                {"kind":"calendar","wide":false}, {"kind":"insights","wide":false},
                {"kind":"challenge","wide":false}, {"kind":"instances","wide":false},
                {"kind":"servers","wide":false}
            ]
        }
    });
    for key in ["navigation", "accent", "home"] {
        let Some(Value::Object(group)) = data.get_mut(key) else {
            continue;
        };
        group.retain(|leaf, value| generated[key].get(leaf) != Some(value));
        if group.is_empty() {
            data.remove(key);
        }
    }
    data.retain(|key, value| generated.get(key) != Some(value));
}

fn quarantine(path: &Path, paths: &DataDir) -> Result<SettingsOrigin, SettingsError> {
    let invalid = (0..)
        .map(|index| paths.settings_quarantine(index))
        .find(|candidate| !candidate.exists())
        .ok_or_else(|| SettingsError::Quarantine {
            path: path.to_owned(),
            source: io::Error::new(io::ErrorKind::AlreadyExists, "no free quarantine path"),
        })?;
    fs::rename(path, &invalid).map_err(|source| SettingsError::Quarantine {
        path: path.to_owned(),
        source,
    })?;

    Ok(SettingsOrigin::Quarantined { path: invalid })
}

fn write_document(path: &Path, document: &Patch) -> Result<(), SettingsError> {
    let bytes = serde_json::to_vec_pretty(document).map_err(|source| SettingsError::Write {
        path: path.to_owned(),
        source: source.into(),
    })?;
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
