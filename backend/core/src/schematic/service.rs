// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop file access and application defaults for the schematic workshop.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub use axlauncher_schematic::{
    EditMode, PreviewBlockEdit, PreviewBlockState, PreviewChunkDescriptor, PreviewMaterial,
    PreviewMetadata, PreviewRegion, PreviewSession, PreviewTransform,
};
use axlauncher_schematic::{ExportFormat, MAX_FILE_SIZE};

pub mod files;

pub fn open(path: &Path, cancellation: &AtomicBool) -> Result<PreviewSession, String> {
    if cancellation.load(Ordering::Relaxed) {
        return Err("Schematic preview request was cancelled".into());
    }
    let file = axlauncher_storage::open_for_read(path).map_err(|error| error.to_string())?;
    if file.metadata().map_err(|error| error.to_string())?.len() > MAX_FILE_SIZE {
        return Err("The schematic is larger than the 256 MiB limit".into());
    }
    axlauncher_schematic::decode(file, path, cancellation)
}

pub fn export(doc: &PreviewSession, litematic: bool) -> Result<Vec<u8>, String> {
    let format = if litematic {
        ExportFormat::Litematic {
            default_author: crate::BRAND_NAME,
        }
    } else {
        ExportFormat::SpongeV3
    };
    axlauncher_schematic::export(doc, format)
}

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/schematic/service.rs"]
mod tests;
