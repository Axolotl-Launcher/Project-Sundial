// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::data::{DataRoot, observe_storage, write_export};
use axlauncher_observability::{OperationGuard, TraceContext};
use std::{fs::File, io::Read, path::Path};

pub use axlauncher_banner::*;
pub use axlauncher_state::banner_designer::{
    BannerDesignerError, BannerDesignerState, ExportPreference, RECENT_LIMIT, RecentBanner,
};

pub fn load(root: &DataRoot) -> Result<BannerDesignerState, BannerDesignerError> {
    observe_storage(
        OperationGuard::new("banner.load", TraceContext::root()),
        || axlauncher_state::banner_designer::load(&root.0),
    )
}

pub fn update(
    root: &DataRoot,
    edit: impl FnOnce(&mut BannerDesignerState),
) -> Result<BannerDesignerState, BannerDesignerError> {
    observe_storage(
        OperationGuard::new("banner.update", TraceContext::root()),
        || axlauncher_state::banner_designer::update(&root.0, edit).map(|(_, state)| state),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportFileError {
    TooLarge,
    Unreadable(String),
}

pub fn read_import(path: &Path) -> Result<String, ImportFileError> {
    observe_storage(
        OperationGuard::new("banner.read_import", TraceContext::root()),
        || {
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
        },
    )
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

pub fn save_export(path: &Path, text: &str) -> Result<(), String> {
    write_export(
        OperationGuard::new("banner.save_export", TraceContext::root()),
        path,
        text.as_bytes(),
    )
    .map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/lab/banner_designer.rs"]
mod tests;
