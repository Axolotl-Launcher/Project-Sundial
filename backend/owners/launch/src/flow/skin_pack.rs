// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Apply the saved offline appearance to this launch through a private resource pack.
use std::{
    fs,
    io::{self, Cursor, Read, Write},
    path::Path,
};

use axlauncher_storage::{AtomicFile, ManagedFile, VersionPath, write_atomic};
use serde_json::{Value, json};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    LaunchRequest, Version,
    language::{option, read_options, set_option},
};

const MARK: &[u8] = b"Axolotl offline player appearance";
const PACKS: &str = "resourcePacks:";
// Minecraft 1.13 introduced file/ IDs. Format 65 introduced major/minor ranges.
const FILE_ID_FORMAT: u32 = 4;
const RANGE_FORMAT: u32 = 65;
// Bound decompression of version.json from third-party client jars.
const MAX_METADATA_BYTES: u64 = 64 * 1024;

pub(crate) fn prepare(
    request: &LaunchRequest,
    version: &Version,
    skin: Option<&[u8]>,
) -> io::Result<()> {
    let directory = &request.instance_directory;
    let pack = ManagedFile::OfflineSkinPack.path(directory);
    if skin.is_none() && !pack.try_exists()? {
        return Ok(());
    }
    let jar = request
        .game_root
        .version_path(version.jar_id(), VersionPath::ClientJar);
    let base = request
        .game_language
        .as_ref()
        .map_or(version.jar_id(), |language| language.minecraft());
    let options = ManagedFile::InstanceOptions.path(directory);
    apply(&pack, &options, skin, &jar, base)
}

fn apply(
    pack: &Path,
    options: &Path,
    skin: Option<&[u8]>,
    jar: &Path,
    base: &str,
) -> io::Result<()> {
    let Some(png) = skin else {
        return sync(pack, options, None);
    };
    let Some(format) = pack_format(jar, base) else {
        tracing::warn!(
            version = base,
            "Cannot determine the offline skin resource pack format"
        );
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "Cannot apply the offline skin to {base}: unknown resource pack format. Reset the offline skin or repair the client jar."
            ),
        ));
    };
    sync(pack, options, Some((png, format)))
}

fn sync(pack: &Path, options: &Path, skin: Option<(&[u8], [u32; 2])>) -> io::Result<()> {
    let exists = pack.try_exists()?;
    if exists && !owned(pack) {
        if skin.is_none() {
            return Ok(());
        }
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Offline skin pack name is already in use",
        ));
    }
    if !exists && skin.is_none() {
        return Ok(());
    }
    let name = pack
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("Invalid skin pack path"))?;
    let before = read_options(options)?;
    let after = configure(&before, name, skin.map(|(_, format)| format[0]))?;
    if let Some((png, format)) = skin {
        let bytes = archive(png, format)?;
        let mut pending = AtomicFile::new(pack)?;
        pending.file().write_all(&bytes)?;
        if exists {
            pending.commit(pack)?;
        } else {
            pending.commit_new(pack)?;
        }
    }
    if before != after {
        write_atomic(options, after.as_bytes())?;
    }
    if skin.is_none() && exists {
        fs::remove_file(pack)?;
    }
    Ok(())
}

fn owned(path: &Path) -> bool {
    fs::File::open(path)
        .ok()
        .and_then(|file| ZipArchive::new(file).ok())
        .is_some_and(|archive| archive.comment() == MARK)
}

#[axlauncher_attributes::compat_scope]
fn configure(input: &str, name: &str, format: Option<u32>) -> io::Result<String> {
    let original = option(input.trim_start_matches('\u{feff}'), PACKS).unwrap_or("[]");
    let mut selected: Vec<String> = serde_json::from_str(original).map_err(io::Error::other)?;
    let modern = format!("file/{name}");
    selected.retain(|id| id != name && id != &modern);
    if let Some(format) = format {
        selected.push(match format {
            #[compat(
                reason = "Minecraft before 1.13 stores local resource packs by bare filename in options.txt",
                remove_when = "Minecraft versions prior to 1.13 are dropped"
            )]
            old if old < FILE_ID_FORMAT => name.to_owned(),
            _ => modern,
        });
    }
    let next = serde_json::to_string(&selected).map_err(io::Error::other)?;
    if next == original {
        return Ok(input.to_owned());
    }
    Ok(set_option(input, PACKS, &next))
}

fn pack_format(jar: &Path, base: &str) -> Option<[u32; 2]> {
    let mut archive = ZipArchive::new(fs::File::open(jar).ok()?).ok()?;
    let metadata: Value = match archive.by_name("version.json") {
        Ok(entry) if entry.size() <= MAX_METADATA_BYTES => {
            serde_json::from_reader(entry.take(MAX_METADATA_BYTES)).ok()?
        }
        Err(zip::result::ZipError::FileNotFound) => Value::Null,
        _ => return None,
    };
    let pack = &metadata["pack_version"];
    if let Some(major) = pack.get("resource_major") {
        let minor = pack["resource_minor"].as_u64().unwrap_or_default();
        return Some([major.as_u64()?.try_into().ok()?, minor.try_into().ok()?]);
    }
    historical_format(pack, base)
}

#[axlauncher_attributes::compat(
    reason = "Earlier client jars use pack_version.resource, a single integer pack_version, or omit version.json entirely",
    remove_when = "All supported client jars provide pack_version.resource_major"
)]
fn historical_format(pack: &Value, base: &str) -> Option<[u32; 2]> {
    if !pack.is_null() {
        let major = pack.get("resource").unwrap_or(pack).as_u64()?;
        return Some([major.try_into().ok()?, 0]);
    }
    let minor = base
        .strip_prefix("1.")?
        .split('.')
        .next()?
        .parse::<u32>()
        .ok()?;
    let format = match minor {
        6..=8 => 1,
        9..=10 => 2,
        11..=12 => 3,
        13..=14 => 4,
        15 => 5,
        16 => 6,
        17 => 7,
        _ => return None,
    };
    Some([format, 0])
}

fn archive(png: &[u8], format: [u32; 2]) -> io::Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.set_raw_comment(MARK.into())?;
    let options = SimpleFileOptions::default();
    let mut metadata = json!({"description":"Axolotl-2.0 · Offline skin"});
    if format[0] >= RANGE_FORMAT {
        metadata["min_format"] = json!(format);
        metadata["max_format"] = json!(format);
    } else {
        metadata["pack_format"] = json!(format[0]);
    }
    zip.start_file("pack.mcmeta", options)?;
    zip.write_all(json!({"pack":metadata}).to_string().as_bytes())?;
    for name in [
        "alex", "ari", "efe", "kai", "makena", "noor", "steve", "sunny", "zuri",
    ] {
        for model in ["slim", "wide"] {
            zip.start_file(
                format!("assets/minecraft/textures/entity/player/{model}/{name}.png"),
                options,
            )?;
            zip.write_all(png)?;
        }
    }
    for name in ["alex", "steve"] {
        zip.start_file(
            format!("assets/minecraft/textures/entity/{name}.png"),
            options,
        )?;
        zip.write_all(png)?;
    }
    Ok(zip.finish()?.into_inner())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/launch/src/flow/skin_pack.rs"]
mod tests;
