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

pub(crate) fn prepare(
    request: &LaunchRequest,
    version: &Version,
    skin: Option<&[u8]>,
) -> io::Result<()> {
    let directory = &request.instance_directory;
    let pack = ManagedFile::offline_skin_pack(directory);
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
    let format = skin.and_then(|_| pack_format(&jar, base));
    let options = ManagedFile::InstanceOptions.path(directory);
    sync(&pack, &options, skin.zip(format))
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

fn configure(input: &str, name: &str, format: Option<u32>) -> io::Result<String> {
    let original = option(input.trim_start_matches('\u{feff}'), PACKS).unwrap_or("[]");
    let mut selected: Vec<String> = serde_json::from_str(original).map_err(io::Error::other)?;
    let modern = format!("file/{name}");
    selected.retain(|id| id != name && id != &modern);
    if let Some(format) = format {
        selected.push(if format >= 4 { modern } else { name.to_owned() });
    }
    let next = serde_json::to_string(&selected).map_err(io::Error::other)?;
    if next == original {
        return Ok(input.to_owned());
    }
    Ok(set_option(input, PACKS, &next))
}

fn pack_format(jar: &Path, base: &str) -> Option<[u32; 2]> {
    let mut archive = ZipArchive::new(fs::File::open(jar).ok()?).ok()?;
    if let Ok(entry) = archive.by_name("version.json") {
        let metadata: Value = serde_json::from_reader(entry.take(65536)).ok()?;
        let pack = &metadata["pack_version"];
        let major = pack
            .get("resource_major")
            .or_else(|| pack.get("resource"))
            .or_else(|| pack.as_u64().map(|_| pack));
        if let Some(major) = major.and_then(Value::as_u64) {
            let minor = pack["resource_minor"].as_u64().unwrap_or_default();
            return Some([major.try_into().ok()?, minor.try_into().ok()?]);
        }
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
    let mut metadata = json!({"description":"Axolotl · Offline skin"});
    if format[0] >= 65 {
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
