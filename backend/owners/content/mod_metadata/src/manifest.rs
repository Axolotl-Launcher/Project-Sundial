// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::Loader;
use serde::Deserialize;
use std::io::{self, Read, Seek};

const MAX_DESCRIPTOR: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModManifest {
    pub loader: Loader,
    pub id: String,
    pub version: Option<String>,
    pub name: Option<String>,
    pub mixin_configs: Vec<String>,
}

// no-trace: descriptor decoder over a caller-supplied reader, invoked per archive during scans.
pub fn read_manifest(jar: impl Read + Seek) -> io::Result<Vec<ModManifest>> {
    let mut archive = zip::ZipArchive::new(jar).map_err(io::Error::other)?;
    descriptors(&mut archive)
}

fn descriptors<R: Read + Seek>(archive: &mut zip::ZipArchive<R>) -> io::Result<Vec<ModManifest>> {
    let mut manifests = Vec::new();
    for (file, loader) in [
        ("fabric.mod.json", Loader::Fabric),
        ("quilt.mod.json", Loader::Quilt),
        ("META-INF/mods.toml", Loader::Forge),
        ("META-INF/neoforge.mods.toml", Loader::NeoForge),
    ] {
        let Some(text) = entry(archive, file)? else {
            continue;
        };
        let mut parsed = match loader {
            Loader::Fabric | Loader::Quilt => json_manifest(&text, loader)?,
            Loader::Forge | Loader::NeoForge => toml_manifests(&text, loader)?,
        };
        manifests.append(&mut parsed);
    }
    if !manifests.is_empty()
        && let Some(text) = entry(archive, "META-INF/MANIFEST.MF")?
    {
        let mixins = manifest_mixins(&text);
        for manifest in &mut manifests {
            manifest.mixin_configs.extend(mixins.iter().cloned());
            manifest.mixin_configs.sort();
            manifest.mixin_configs.dedup();
        }
    }
    Ok(manifests)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Mod,
    Resources,
    Shaders,
    Data,
}

// no-trace: the caller traces inspection or staging around this archive decoder.
pub fn archive_kinds(input: impl Read + Seek) -> io::Result<Vec<ArchiveKind>> {
    let mut zip = zip::ZipArchive::new(input).map_err(io::Error::other)?;
    let mut kinds = Vec::new();
    if descriptors(&mut zip)?
        .iter()
        .any(|item| !item.id.trim().is_empty())
    {
        return Ok(vec![ArchiveKind::Mod]);
    }
    let mut assets = false;
    let mut data = false;
    let mut shaders = false;
    let mut classes = false;
    for name in zip.file_names() {
        let name = name.map_err(io::Error::other)?;
        if name.ends_with('/') || name.split('/').any(|part| matches!(part, "" | "." | "..")) {
            continue;
        }
        if name == "mcmod.info" {
            return Ok(vec![ArchiveKind::Mod]);
        }
        classes |= name.ends_with(".class");
        assets |= name.starts_with("assets/");
        data |= name.starts_with("data/");
        shaders |= name.starts_with("shaders/")
            && matches!(
                name.rsplit_once('.'),
                Some((_, "vsh" | "fsh" | "gsh" | "csh" | "glsl" | "properties"))
            );
    }
    if classes
        && let Some(text) = entry(&mut zip, "META-INF/MANIFEST.MF")?
        && declares_mod_entrypoint(&text)
    {
        return Ok(vec![ArchiveKind::Mod]);
    }
    if shaders {
        kinds.push(ArchiveKind::Shaders);
    }
    if let Some(text) = entry(&mut zip, "pack.mcmeta")?
        && serde_json::from_str::<serde_json::Value>(&text)
            .is_ok_and(|meta| meta["pack"].is_object())
    {
        if assets {
            kinds.push(ArchiveKind::Resources);
        }
        if data {
            kinds.push(ArchiveKind::Data);
        }
    }
    Ok(kinds)
}

fn entry<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> io::Result<Option<String>> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(io::Error::other(error)),
    };
    if file.size() > MAX_DESCRIPTOR {
        return Ok(None);
    }
    let mut text = String::new();
    file.take(MAX_DESCRIPTOR + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_DESCRIPTOR {
        return Ok(None);
    }
    Ok(Some(text))
}

fn json_manifest(text: &str, loader: Loader) -> io::Result<Vec<ModManifest>> {
    let document: serde_json::Value = serde_json::from_str(text).map_err(io::Error::other)?;
    let metadata = document.get("quilt_loader").unwrap_or(&document);
    let id = metadata
        .get("id")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| io::Error::other("mod descriptor has no ID"))?;
    let name = metadata.get("name").or_else(|| {
        metadata
            .get("metadata")
            .and_then(|metadata| metadata.get("name"))
    });
    let mixins = document.get("mixins").or_else(|| document.get("mixin"));
    Ok(vec![ModManifest {
        loader,
        id: id.to_owned(),
        version: string(metadata.get("version")),
        name: string(name),
        mixin_configs: mixins.map(mixin_configs).unwrap_or_default(),
    }])
}

fn string(value: Option<&serde_json::Value>) -> Option<String> {
    value.and_then(serde_json::Value::as_str).map(str::to_owned)
}

fn mixin_configs(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::String(value) => vec![value.clone()],
        serde_json::Value::Array(values) => values.iter().flat_map(mixin_configs).collect(),
        serde_json::Value::Object(value) => string(value.get("config")).into_iter().collect(),
        _ => Vec::new(),
    }
}

#[derive(Deserialize)]
struct TomlManifest {
    #[serde(default)]
    mods: Vec<TomlMod>,
}
#[derive(Deserialize)]
struct TomlMod {
    #[serde(rename = "modId")]
    id: String,
    version: Option<String>,
    #[serde(rename = "displayName")]
    name: Option<String>,
}

fn toml_manifests(text: &str, loader: Loader) -> io::Result<Vec<ModManifest>> {
    let document: TomlManifest = toml::from_str(text).map_err(io::Error::other)?;
    Ok(document
        .mods
        .into_iter()
        .map(|metadata| ModManifest {
            loader,
            id: metadata.id,
            version: metadata.version,
            name: metadata.name,
            mixin_configs: Vec::new(),
        })
        .collect())
}

fn declares_mod_entrypoint(text: &str) -> bool {
    text.lines()
        .take_while(|line| !line.is_empty())
        .any(|line| {
            line.split_once(':').is_some_and(|(key, value)| {
                !value.trim().is_empty()
                    && (key.eq_ignore_ascii_case("FMLCorePlugin")
                        || key.eq_ignore_ascii_case("TweakClass"))
            })
        })
}

fn manifest_mixins(text: &str) -> Vec<String> {
    let mut unfolded = String::new();
    for line in text.lines() {
        if let Some(continuation) = line.strip_prefix(' ') {
            unfolded.push_str(continuation);
        } else {
            unfolded.push('\n');
            unfolded.push_str(line);
        }
    }
    unfolded
        .lines()
        .filter_map(|line| line.strip_prefix("MixinConfigs:"))
        .flat_map(|configs| configs.split(','))
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/mod_metadata/src/manifest.rs"]
mod tests;
