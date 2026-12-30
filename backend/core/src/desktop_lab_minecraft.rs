// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop access to the shared Lab Minecraft data bundle.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use axlauncher_lab_minecraft::Resources;
use axlauncher_storage::{LabMinecraft, cached_lab_minecraft};

use super::data::DataRoot;

/// The verified extracted bundle and its decoded document caches.
pub struct Bundle {
    _storage: LabMinecraft,
    resources: Resources,
}

impl Bundle {
    /// The shared document access for this data root.
    // no-trace: Pure accessor over an already opened bundle.
    pub fn resources(&self) -> &Resources {
        &self.resources
    }
}

static LIVE: Mutex<Vec<((PathBuf, PathBuf), Weak<Bundle>)>> = Mutex::new(Vec::new());

/// Shared Minecraft item data for `root`, extracted once and reused in process.
///
/// Live bundles are reused across callers in the same process; a bundle is
/// extracted again after its last handle is dropped. The key includes the
/// cache root because two data roots can share an identity with separate caches.
// no-trace: On-demand cache facade with bounded diagnostics, not a business command.
pub fn bundle(root: &DataRoot) -> Result<Arc<Bundle>, String> {
    let key = (root.identity().to_path_buf(), root.cache().to_path_buf());
    if let Some(existing) = live_bundle(&key) {
        return Ok(existing);
    }
    let storage = cached_lab_minecraft(&root.0).map_err(|error| error.to_string())?;
    let bundle = Arc::new(Bundle {
        resources: Resources::open(storage.root()),
        _storage: storage,
    });
    let mut live = LIVE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    live.retain(|(_, bundle)| bundle.strong_count() > 0);
    if let Some(existing) = live
        .iter()
        .find(|(scope, _)| scope == &key)
        .and_then(|(_, bundle)| bundle.upgrade())
    {
        return Ok(existing);
    }
    live.push((key, Arc::downgrade(&bundle)));
    Ok(bundle)
}

fn live_bundle(key: &(PathBuf, PathBuf)) -> Option<Arc<Bundle>> {
    let mut live = LIVE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    live.retain(|(_, bundle)| bundle.strong_count() > 0);
    live.iter()
        .find(|(scope, _)| scope == key)
        .and_then(|(_, bundle)| bundle.upgrade())
}

#[cfg(test)]
#[path = "../../../tests/backend/core/src/desktop_lab_minecraft.rs"]
mod tests;
