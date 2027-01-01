// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::desktop::{
    data::DataRoot, instance_discovery::discover_roots, instance_model::InstanceRoot,
};
pub use axlauncher_state::schematics::Change;
use axlauncher_state::{locations, profile};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub fn recent(data: &DataRoot, change: Option<Change>) -> Result<Vec<PathBuf>, String> {
    axlauncher_state::schematics::recent(&data.0, change)
}

pub fn instances(data: &DataRoot) -> Result<BTreeMap<PathBuf, (String, String)>, String> {
    let locations = locations::load_locations(&data.0).map_err(|e| e.to_string())?;
    let roots = std::iter::once(InstanceRoot::Workspace).chain(
        locations
            .minecraft_roots()
            .cloned()
            .map(InstanceRoot::Minecraft),
    );
    let mut files = BTreeMap::new();
    for instance in discover_roots(Some(&data.0), roots)
        .into_iter()
        .flat_map(|(_, d)| d.instances)
    {
        let directory = instance.location().working_directory();
        let resources = profile::scan_kind(directory, axlauncher_domain::ResourceKind::Schematic)
            .map_err(|e| e.to_string())?;
        for resource in resources {
            files.insert(
                directory.join(&resource.relative_path),
                (instance.name().to_string(), resource.relative_path),
            );
        }
    }
    Ok(files)
}

pub fn save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    axlauncher_storage::write_atomic(path, bytes).map_err(|e| e.to_string())
}
