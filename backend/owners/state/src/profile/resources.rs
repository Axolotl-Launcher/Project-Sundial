// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use axlauncher_storage::ManagedFile;

pub use axlauncher_domain::ResourceKind;

use super::is_link;

pub(super) fn relative_path(path: &str) -> bool {
    !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.ends_with(['.', ' ']))
}

const RESOURCE_KINDS: [ResourceKind; 7] = [
    ResourceKind::Mod,
    ResourceKind::ResourcePack,
    ResourceKind::ShaderPack,
    ResourceKind::DataPack,
    ResourceKind::Schematic,
    ResourceKind::World,
    ResourceKind::Screenshot,
];
pub const SCHEMATICS_FOLDER: &str = "schematics";
pub(super) const MODS_FOLDER: &str = "mods";
pub(super) const RESOURCE_PACKS_FOLDER: &str = "resourcepacks";
pub(super) const SHADER_PACKS_FOLDER: &str = "shaderpacks";
const DISABLED_SUFFIX: &str = ".disabled";

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Resource {
    pub relative_path: String,
    pub kind: ResourceKind,
    pub size_bytes: Option<u64>,
    pub modified: Option<SystemTime>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToggleState {
    pub enabled: bool,
    pub counterpart: String,
}

pub fn toggle_state(kind: ResourceKind, path: &str) -> Option<ToggleState> {
    let base_path = toggle_base_path(kind, path)?;
    let enabled = base_path == path;
    let counterpart = if enabled {
        format!("{path}{DISABLED_SUFFIX}")
    } else {
        base_path.to_owned()
    };
    Some(ToggleState {
        enabled,
        counterpart,
    })
}

pub fn scan_resources(root: &Path) -> io::Result<Vec<Resource>> {
    scan_inventory(root, RESOURCE_KINDS)
}

pub fn content_kind(path: &str) -> Option<ResourceKind> {
    let (parent, _) = path.rsplit_once('/')?;
    let kind = match parent {
        MODS_FOLDER => ResourceKind::Mod,
        RESOURCE_PACKS_FOLDER => ResourceKind::ResourcePack,
        SHADER_PACKS_FOLDER => ResourceKind::ShaderPack,
        "datapacks" => ResourceKind::DataPack,
        _ => {
            let world = parent.strip_prefix("saves/")?.strip_suffix("/datapacks")?;
            if world.is_empty() || world.contains('/') {
                return None;
            }
            ResourceKind::DataPack
        }
    };
    toggle_base_path(kind, path)?;
    Some(kind)
}

pub fn scan_kind(root: &Path, kind: ResourceKind) -> io::Result<Vec<Resource>> {
    scan_inventory(root, [kind])
}

pub(super) fn scan_content_folder(
    directory: &Path,
    folder: &str,
    kind: ResourceKind,
) -> io::Result<Vec<Resource>> {
    let mut entries = Vec::new();
    visit_files(directory, false, |path, metadata| {
        collect_entry(folder, kind, &path, &metadata, &mut entries);
    })?;
    entries.sort_unstable_by(|left, right| left.relative_path.cmp(&right.relative_path));
    Ok(entries)
}

pub fn data_pack_worlds(root: &Path) -> io::Result<Vec<String>> {
    Ok(scan_kind(root, ResourceKind::World)?
        .into_iter()
        .filter_map(|entry| {
            entry
                .relative_path
                .strip_prefix("saves/")
                .map(str::to_owned)
        })
        .filter(|name| axlauncher_domain::is_portable_directory_name(name))
        .collect())
}

fn scan_inventory(
    root: &Path,
    kinds: impl IntoIterator<Item = ResourceKind>,
) -> io::Result<Vec<Resource>> {
    validate_root(root)?;
    let mut resources = Vec::new();
    for kind in kinds {
        collect_kind(root, kind, &mut resources)?;
    }
    resources.sort_unstable_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(resources)
}

fn collect_kind(root: &Path, kind: ResourceKind, resources: &mut Vec<Resource>) -> io::Result<()> {
    let folder = match kind {
        ResourceKind::Mod => MODS_FOLDER,
        ResourceKind::ResourcePack => RESOURCE_PACKS_FOLDER,
        ResourceKind::ShaderPack => SHADER_PACKS_FOLDER,
        ResourceKind::DataPack => "datapacks",
        ResourceKind::Schematic => SCHEMATICS_FOLDER,
        ResourceKind::World => return scan_saves(root, kind, resources),
        ResourceKind::Screenshot => "screenshots",
    };
    scan_folder(root, folder, kind, resources)?;
    if kind == ResourceKind::DataPack {
        skip_unreadable(scan_saves(root, kind, resources))?;
    }
    Ok(())
}

pub fn count_enabled_mods(root: &Path) -> io::Result<usize> {
    let mut count = 0;
    visit(&ManagedFile::InstanceMods.path(root), |entry, metadata| {
        if metadata.is_file()
            && entry
                .file_name()
                .to_str()
                .and_then(|name| resource_state(ResourceKind::Mod, name))
                == Some(Some(true))
        {
            count += 1;
        }
        Ok(())
    })?;
    Ok(count)
}

fn validate_root(root: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(root)?;
    if !metadata.is_dir() || is_link(&metadata) {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            "invalid resource root",
        ));
    }
    Ok(())
}

// no-trace: directory reads run under the browser query span
pub fn schematic_files(root: &Path) -> io::Result<Vec<(PathBuf, fs::Metadata)>> {
    validate_root(root)?;
    let mut files = Vec::new();
    visit_files(&root.join(SCHEMATICS_FOLDER), true, |path, metadata| {
        if toggle_base_path(ResourceKind::Schematic, &path.to_string_lossy()).is_some() {
            files.push((path, metadata));
        }
    })?;
    files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn scan_folder(
    root: &Path,
    folder: &str,
    kind: ResourceKind,
    resources: &mut Vec<Resource>,
) -> io::Result<()> {
    let directory = if kind == ResourceKind::Mod {
        ManagedFile::InstanceMods.path(root)
    } else {
        root.join(folder)
    };
    visit_files(
        &directory,
        kind == ResourceKind::Schematic,
        |path, metadata| {
            collect_entry(folder, kind, &path, &metadata, resources);
        },
    )
}

fn collect_entry(
    folder: &str,
    kind: ResourceKind,
    path: &Path,
    metadata: &fs::Metadata,
    resources: &mut Vec<Resource>,
) {
    let Some(name) = path.to_str() else { return };
    let Some(enabled) = resource_state(kind, name) else {
        return;
    };
    let name = name.replace(std::path::MAIN_SEPARATOR, "/");
    resources.push(Resource {
        relative_path: format!("{folder}/{name}"),
        kind,
        size_bytes: Some(metadata.len()),
        modified: metadata.modified().ok(),
        enabled,
    });
}

fn visit_files(
    directory: &Path,
    recursive: bool,
    mut file: impl FnMut(PathBuf, fs::Metadata),
) -> io::Result<()> {
    let mut pending = vec![PathBuf::new()];
    while let Some(folder) = pending.pop() {
        let current = if folder.as_os_str().is_empty() {
            directory.to_owned()
        } else {
            directory.join(&folder)
        };
        visit(&current, |entry, metadata| {
            let path = folder.join(entry.file_name());
            match metadata.file_type() {
                kind if recursive && kind.is_dir() => pending.push(path),
                kind if kind.is_file() => file(path, metadata),
                _ => (),
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn scan_saves(root: &Path, kind: ResourceKind, resources: &mut Vec<Resource>) -> io::Result<()> {
    visit(&ManagedFile::InstanceSaves.path(root), |entry, metadata| {
        let Some(name) = entry
            .file_name()
            .into_string()
            .ok()
            .filter(|_| metadata.is_dir())
        else {
            return Ok(());
        };
        let relative_path = format!("saves/{name}");
        if kind == ResourceKind::DataPack {
            return skip_unreadable(scan_folder(
                root,
                &format!("{relative_path}/datapacks"),
                kind,
                resources,
            ));
        }
        let level = ManagedFile::WorldMarker.path(&entry.path());
        if fs::symlink_metadata(level)
            .is_ok_and(|metadata| metadata.is_file() && !is_link(&metadata))
        {
            resources.push(Resource {
                relative_path,
                kind,
                size_bytes: None,
                modified: metadata.modified().ok(),
                enabled: None,
            });
        }
        Ok(())
    })
}

fn skip_unreadable(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Ok(()),
        result => result,
    }
}

fn visit(
    directory: &Path,
    mut entry: impl FnMut(fs::DirEntry, fs::Metadata) -> io::Result<()>,
) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !metadata.is_dir() || is_link(&metadata) {
        return Ok(());
    }
    for item in fs::read_dir(directory)? {
        let item = item?;
        match fs::symlink_metadata(item.path()) {
            Ok(metadata) if !is_link(&metadata) => entry(item, metadata)?,
            Ok(_) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub fn is_screenshot_name(name: &str) -> bool {
    axlauncher_domain::is_portable_directory_name(name)
        && has_extension(name, &["png", "jpg", "jpeg", "webp"])
}

fn resource_state(kind: ResourceKind, name: &str) -> Option<Option<bool>> {
    if kind == ResourceKind::Screenshot {
        return has_extension(name, &["png"]).then_some(None);
    }
    toggle_base_path(kind, name).map(|base_name| Some(base_name == name))
}

fn toggle_base_path(kind: ResourceKind, path: &str) -> Option<&str> {
    let extensions: &[&str] = match kind {
        ResourceKind::Mod => &["jar"],
        ResourceKind::ResourcePack | ResourceKind::ShaderPack | ResourceKind::DataPack => &["zip"],
        ResourceKind::Schematic => &["litematic", "schematic", "schem", "nbt"],
        ResourceKind::World | ResourceKind::Screenshot => return None,
    };
    let base_path = match kind {
        ResourceKind::Mod => path.strip_suffix(DISABLED_SUFFIX).unwrap_or(path),
        _ => path.trim_end_matches(DISABLED_SUFFIX),
    };
    let base_name = base_path.rsplit('/').next()?;
    has_extension(base_name, extensions).then_some(base_path)
}

fn has_extension(name: &str, extensions: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|expected| ext.eq_ignore_ascii_case(expected))
        })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/state/src/profile/resources.rs"]
mod tests;
