// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use std::io::{self, Read};
use std::path::Path;

const MAX_LAB_DOCUMENT_BYTES: u64 = 16 * 1024 * 1024;

fn check_length(length: impl TryInto<u64>) -> io::Result<()> {
    if !length
        .try_into()
        .is_ok_and(|size| size <= MAX_LAB_DOCUMENT_BYTES)
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

// no-trace: the desktop operation observes the complete Lab document read.
pub(crate) fn read_lab_document(path: &Path) -> io::Result<Vec<u8>> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    check_length(metadata.len())?;
    let file = axlauncher_storage::open_for_read(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_LAB_DOCUMENT_BYTES + 1)
        .read_to_end(&mut bytes)?;
    check_length(bytes.len())?;
    Ok(bytes)
}

// no-trace: the desktop operation observes the entire locked Lab document update.
pub(crate) fn write_lab_document(path: &Path, bytes: &[u8]) -> io::Result<()> {
    check_length(bytes.len())?;
    axlauncher_storage::write_atomic(path, bytes)
}

#[derive(Deserialize)]
pub(crate) struct Schema {
    pub(crate) schema_version: u32,
}

pub(crate) fn read_preference<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}
