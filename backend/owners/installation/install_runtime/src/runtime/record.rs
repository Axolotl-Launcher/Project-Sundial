// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use axlauncher_storage::{DirectoryDocument, write_atomic};

use super::{RuntimeError, RuntimeFile, safe_join};

pub(super) type Record = BTreeMap<String, String>;

pub(super) fn read(directory: &Path) -> Option<Record> {
    let bytes = fs::read(DirectoryDocument::RuntimeReceipt.path(directory)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(super) fn invalidate(directory: &Path) -> Result<(), RuntimeError> {
    let path = DirectoryDocument::RuntimeReceipt.path(directory);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(source) => Err(RuntimeError::Write { path, source }),
    }
}

pub(super) fn publish(directory: &Path, record: &Record) -> Result<(), RuntimeError> {
    let bytes = serde_json::to_vec(record).map_err(|error| RuntimeError::Malformed {
        reason: error.to_string(),
    })?;
    let path = DirectoryDocument::RuntimeReceipt.path(directory);
    write_atomic(&path, &bytes).map_err(|source| RuntimeError::Write { path, source })
}

pub(super) fn from_manifest(files: &BTreeMap<String, RuntimeFile>) -> Record {
    files
        .iter()
        .filter(|(_, file)| file.kind == "file")
        .filter_map(|(name, file)| Some((name.clone(), file.digest()?.to_string())))
        .collect()
}

pub(super) fn matches(directory: &Path, recorded: &Record) -> bool {
    recorded.iter().all(|(name, digest)| {
        let Some(target) = safe_join(directory, name) else {
            return false;
        };
        fs::File::open(&target)
            .ok()
            .and_then(|source| axlauncher_network::verify_reader(source, digest).ok())
            .is_some_and(|matches| matches)
    })
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/installation/install_runtime/src/runtime/record.rs"]
mod tests;
