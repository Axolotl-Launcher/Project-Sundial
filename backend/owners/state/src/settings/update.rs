// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_storage::{DataDir, Document};

use super::{
    SettingsData, SettingsError, configured_settings, lock_settings, read_patch, write_document,
};

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsWrite {
    pub data: SettingsData,
    pub changed: bool,
}

pub fn save_settings(paths: &DataDir, data: &SettingsData) -> Result<(), SettingsError> {
    update_settings(paths, |current| current.clone_from(data)).map(|_| ())
}

pub fn update_settings(
    paths: &DataDir,
    update: impl FnOnce(&mut SettingsData),
) -> Result<SettingsWrite, SettingsError> {
    try_update_settings(paths, |data| {
        update(data);
        Ok(())
    })
}

// no-trace: The desktop settings.commit operation covers this locked read and atomic write.
pub fn try_update_settings(
    paths: &DataDir,
    update: impl FnOnce(&mut SettingsData) -> Result<(), SettingsError>,
) -> Result<SettingsWrite, SettingsError> {
    let _guard = lock_settings(paths)?;
    let path = paths.document(Document::Settings);
    let inherited = configured_settings(paths)?;
    let local = read_patch(&path)?;
    let missing = local.is_none();
    let mut patch = local.unwrap_or_default();
    let mut data = inherited.clone();
    data.overlay(&patch, true);
    let before = data.clone();
    update(&mut data)?;
    let changed = missing || data != before;
    if changed {
        data.write_changes(&before, &inherited, &mut patch)
            .map_err(|source| SettingsError::Write {
                path: path.clone(),
                source: source.into(),
            })?;
        write_document(&path, &patch)?;
    }
    Ok(SettingsWrite { data, changed })
}
