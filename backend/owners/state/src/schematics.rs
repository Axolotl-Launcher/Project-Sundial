// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_storage::{DataDir, Document, write_atomic};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};
#[derive(Serialize, Deserialize)]
struct History {
    schema_version: u32,
    paths: Vec<PathBuf>,
}

pub enum Change {
    Visit(PathBuf),
    Remove(PathBuf),
    Clear,
}

// no-trace: The Lab operation owns the schematic history read and locked update.
pub fn recent(data: &DataDir, change: Option<Change>) -> Result<Vec<PathBuf>, String> {
    let path = data.document(Document::Schematics);
    let _guard =
        axlauncher_storage::lock_history(data, Document::Schematics).map_err(|e| e.to_string())?;
    let mut history: History = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => History {
            schema_version: 1,
            paths: Vec::new(),
        },
        Err(e) => return Err(e.to_string()),
    };
    if history.schema_version != 1 {
        return Err("Unsupported schematic history format".into());
    }
    if let Some(change) = change {
        match change {
            Change::Clear => history.paths.clear(),
            Change::Remove(path) => history.paths.retain(|p| p != &path),
            Change::Visit(path) => {
                history.paths.retain(|p| p != &path);
                history.paths.insert(0, path);
                history.paths.truncate(5);
            }
        }
        let bytes = serde_json::to_vec(&history).map_err(|e| e.to_string())?;
        write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
    }
    Ok(history.paths)
}
