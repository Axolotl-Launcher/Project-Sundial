// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Banner designer domain and document persistence through the State owner.

use super::data::DataRoot;
use std::{fs::File, io::Read, path::Path};

pub use axlauncher_banner::*;
pub use axlauncher_state::banner_designer::{
    BannerDesignerError, BannerDesignerState, ExportPreference, RECENT_LIMIT, RecentBanner,
};

/// Blocking read; call from a background task.
// no-trace: synchronous banner designer state facade over State; no events or waits.
pub fn load(root: &DataRoot) -> Result<BannerDesignerState, BannerDesignerError> {
    axlauncher_state::banner_designer::load(&root.0)
}

/// Blocking locked edit; returns the published document.
// no-trace: synchronous banner designer state facade over State; no events or waits.
pub fn update(
    root: &DataRoot,
    edit: impl FnOnce(&mut BannerDesignerState),
) -> Result<BannerDesignerState, BannerDesignerError> {
    axlauncher_state::banner_designer::update(&root.0, edit).map(|(_, state)| state)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportFileError {
    TooLarge,
    Unreadable(String),
}

/// Reads a user-chosen design file, rejecting anything past the import limit.
// no-trace: bounded banner import file read; no events or waits.
pub fn read_import(path: &Path) -> Result<String, ImportFileError> {
    let file = axlauncher_storage::open_for_read(path)
        .map_err(|error| ImportFileError::Unreadable(error.to_string()))?;
    let size = file
        .metadata()
        .map_err(|error| ImportFileError::Unreadable(error.to_string()))?
        .len();
    if size > MAX_IMPORT_BYTES as u64 {
        return Err(ImportFileError::TooLarge);
    }
    let mut text = String::new();
    read_bounded(file, &mut text)?;
    Ok(text)
}

fn read_bounded(file: File, text: &mut String) -> Result<(), ImportFileError> {
    let limit = (MAX_IMPORT_BYTES + 1) as u64;
    let mut bytes = Vec::new();
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(|error| ImportFileError::Unreadable(error.to_string()))?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(ImportFileError::TooLarge);
    }
    *text =
        String::from_utf8(bytes).map_err(|error| ImportFileError::Unreadable(error.to_string()))?;
    Ok(())
}

/// Writes exported item data or design JSON to a user-chosen path.
// no-trace: bounded banner export file write; no events or waits.
pub fn save_export(path: &Path, text: &str) -> Result<(), String> {
    axlauncher_storage::write_atomic(path, text.as_bytes()).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../../../tests/backend/core/src/banner_designer.rs"]
mod tests;
