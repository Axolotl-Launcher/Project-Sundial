// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Index packs in place. Archive entries never become filesystem paths.
//! Only the templates reachable from a start pool need NBT metadata.

mod templates;

use super::{invalid, overlays};
use axlauncher_attributes::compat;
use axlauncher_worker::seed_map::MAX_SNAPSHOT_BYTES;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};
use templates::{roots, template};
use zip::ZipArchive;

const MIB: usize = 1024 * 1024;
/// Maximum number of enabled data packs per map.
const MAX_PACKS: usize = 64;
/// Maximum number of resource layers accepted by a native profile.
const MAX_LAYERS: usize = 256;
/// Maximum number of directory and archive entries indexed across enabled packs.
const MAX_FILES: usize = 65_536;
/// Maximum nesting depth when walking a data pack directory.
const MAX_FOLDER_DEPTH: usize = 32;
/// Maximum byte length of a relative data pack path.
const MAX_PATH_BYTES: usize = 512;
/// Maximum on-disk size of one seed map data pack archive.
const MAX_ARCHIVE_BYTES: usize = 256 * MIB;
/// Maximum file size of one world generation resource before inner gzip decoding.
const MAX_ENTRY_BYTES: usize = 8 * MIB;
/// Maximum uncompressed size of a single starting template.
const MAX_TEMPLATE_NBT_BYTES: usize = 32 * MIB;
/// Total byte budget for JSON resources across active layers.
const MAX_JSON_BYTES: usize = 32 * MIB;
/// Total uncompressed byte budget for structure start templates.
const MAX_TEMPLATE_BYTES: usize = 192 * MIB;

const REGISTRIES: &[&str] = &[
    "worldgen/biome/",
    "tags/worldgen/biome/",
    "dimension/",
    "worldgen/world_preset/",
    "worldgen/multi_noise_biome_source_parameter_list/",
    "worldgen/noise_settings/",
    "worldgen/density_function/",
    "worldgen/noise/",
    "worldgen/structure/",
    "worldgen/structure_set/",
    "worldgen/template_pool/",
];

type Layer = Map<String, Value>;
type Templates = BTreeMap<String, (usize, String)>;

#[compat(
    reason = "Java data packs before 1.21 use the plural structures folder",
    remove_when = "Seed maps no longer support data packs before Java 1.21"
)]
fn template_registry(version: i32) -> &'static str {
    if version >= 12101 {
        "structure"
    } else {
        "structures"
    }
}

enum Source {
    Folder(PathBuf),
    Archive(Box<ZipArchive<File>>),
}

fn safe_path(name: &str) -> bool {
    name.len() <= MAX_PATH_BYTES
        && !name.contains(['\\', ':', '\0'])
        && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn walk(
    dir: &Path,
    prefix: &str,
    names: &mut BTreeSet<String>,
    count: &mut usize,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        *count += 1;
        if *count > MAX_FILES {
            return Err(invalid("Too many files in data pack"));
        }
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type()?;
        if !safe_path(&name) || kind.is_symlink() || name.matches('/').count() > MAX_FOLDER_DEPTH {
            return Err(invalid(format!("Unsafe data pack path {name}")));
        }
        if kind.is_dir() {
            walk(&entry.path(), &format!("{name}/"), names, count)?;
        } else if kind.is_file() {
            names.insert(name);
        }
    }
    Ok(())
}

fn bounded(reader: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid("Data pack exceeds the resource size limit"));
    }
    Ok(bytes)
}

fn archive_names(zip: &ZipArchive<File>) -> io::Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for name in zip.file_names() {
        let name = name?;
        if !safe_path(name.strip_suffix('/').unwrap_or(&name)) {
            return Err(invalid(format!("Unsafe data pack entry {name}")));
        }
        if !name.ends_with('/') {
            names.insert(name.into_owned());
        }
    }
    Ok(names)
}

fn resource_file(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    if !path.symlink_metadata()?.is_file() {
        return Err(invalid("Expected a regular resource file"));
    }
    bounded(File::open(path)?, limit)
}

fn archive_entry(zip: &mut ZipArchive<File>, name: &str, limit: usize) -> io::Result<Vec<u8>> {
    let file = zip.by_name(name)?;
    if file.is_symlink() || file.size() > limit as u64 {
        return Err(invalid(format!("Unsupported data pack entry {name}")));
    }
    bounded(file, limit)
}

impl Source {
    fn open(path: &Path, count: &mut usize) -> io::Result<(Self, BTreeSet<String>)> {
        let meta = path.symlink_metadata()?;
        let mut names = BTreeSet::new();
        if meta.is_dir() {
            walk(path, "", &mut names, count)?;
            return Ok((Self::Folder(path.to_owned()), names));
        }
        if !meta.is_file() || meta.len() > MAX_ARCHIVE_BYTES as u64 {
            return Err(invalid(format!(
                "Expected a data pack folder or an archive up to {} MiB",
                MAX_ARCHIVE_BYTES / MIB
            )));
        }
        let zip = ZipArchive::new(File::open(path)?)?;
        *count = count.saturating_add(zip.len());
        if *count > MAX_FILES {
            return Err(invalid("Too many files in data pack archive"));
        }
        let names = archive_names(&zip)?;
        Ok((Self::Archive(Box::new(zip)), names))
    }

    fn bytes(&mut self, name: &str, limit: usize) -> io::Result<Vec<u8>> {
        match self {
            Self::Folder(dir) => resource_file(&dir.join(name), limit),
            Self::Archive(zip) => archive_entry(zip, name, limit),
        }
    }

    fn json(&mut self, name: &str, budget: &mut usize) -> io::Result<Value> {
        let bytes = self.bytes(name, (*budget).min(MAX_ENTRY_BYTES))?;
        *budget -= bytes.len();
        let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        serde_json::from_slice(body).map_err(|error| invalid(format!("{name} — {error}")))
    }
}

#[derive(Default)]
struct Inputs {
    files: usize,
    sources: Vec<Source>,
    layers: Vec<Layer>,
    templates: Templates,
}

impl Inputs {
    fn add(&mut self, file: &Path, version: i32, budget: &mut usize) -> io::Result<()> {
        let (mut source, names) = Source::open(file, &mut self.files)?;
        let meta = if names.contains("pack.mcmeta") {
            source.json("pack.mcmeta", budget)?
        } else if matches!(source, Source::Archive(_))
            && file
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
        {
            Value::Null
        } else {
            return Err(invalid("Missing pack.mcmeta at the data pack root"));
        };
        if meta.get("filter").is_some() {
            return Err(invalid("Data pack resource filters are unsupported"));
        }
        for directory in overlays::active_roots(&meta, version)? {
            self.read_layer(&mut source, &names, directory, budget)?;
        }
        self.sources.push(source);
        Ok(())
    }

    fn push(&mut self, layer: Layer) -> io::Result<()> {
        if layer.is_empty() {
            return Ok(());
        }
        if self.layers.len() >= MAX_LAYERS {
            return Err(invalid("Too many data pack layers"));
        }
        self.layers.push(layer);
        Ok(())
    }

    fn read_templates(&mut self, version: i32) -> io::Result<()> {
        let registry = template_registry(version);
        let mut layer = Layer::new();
        let mut budget = MAX_TEMPLATE_BYTES;
        let files = roots(&self.layers, registry, self.templates.keys())
            .into_iter()
            .filter_map(|(key, named)| {
                let entry = self.templates.get(&key)?;
                Some((key, named, entry))
            });
        for (key, named, (source, name)) in files {
            let bytes = self.sources[*source].bytes(name, MAX_ENTRY_BYTES)?;
            let value = template(bytes, named, &mut budget)
                .map_err(|error| invalid(format!("{name} — {error}")))?;
            layer.insert(key, value);
        }
        self.push(layer)
    }

    fn read_layer(
        &mut self,
        source: &mut Source,
        names: &BTreeSet<String>,
        directory: &str,
        budget: &mut usize,
    ) -> io::Result<()> {
        let layer = read_resources(
            source,
            names,
            directory,
            budget,
            &mut self.templates,
            self.sources.len(),
        )?;
        self.push(layer)
    }

    fn snapshot(mut self, version: i32, dimensions: Option<Value>) -> io::Result<Option<Value>> {
        self.read_templates(version)?;
        if self.layers.is_empty() && dimensions.is_none() {
            return Ok(None);
        }
        let mut data = Value::Object(Map::new());
        data["packs"] = Value::Array(self.layers.into_iter().map(Value::Object).collect());
        if let Some(dimensions) = dimensions {
            data["dimensions"] = dimensions;
        }
        if serde_json::to_vec(&data)?.len() > MAX_SNAPSHOT_BYTES {
            return Err(invalid(format!(
                "World generation resources exceed {} MiB",
                MAX_SNAPSHOT_BYTES / MIB
            )));
        }
        Ok(Some(data))
    }
}

fn read_resources(
    source: &mut Source,
    names: &BTreeSet<String>,
    directory: &str,
    budget: &mut usize,
    templates: &mut Templates,
    index: usize,
) -> io::Result<Layer> {
    let mut layer = Layer::new();
    let start = if directory.is_empty() {
        "data/".to_owned()
    } else {
        format!("{directory}/data/")
    };
    for name in names
        .range(start.clone()..)
        .take_while(|name| name.starts_with(&start))
    {
        let relative = &name[start.len()..];
        let Some((namespace, tail)) = relative.split_once('/') else {
            continue;
        };
        let key = format!("data/{namespace}/{tail}");
        if key == "data/c/worldgen/biome_colors.json"
            || (tail.ends_with(".json") && REGISTRIES.iter().any(|dir| tail.starts_with(dir)))
        {
            layer.insert(key, source.json(name, budget)?);
        } else if tail.ends_with(".nbt")
            && (tail.starts_with("structure/") || tail.starts_with("structures/"))
        {
            templates.insert(key, (index, name.clone()));
        }
    }
    Ok(layer)
}

pub(super) fn read(
    paths: &[PathBuf],
    version: i32,
    dimensions: Option<Value>,
) -> io::Result<Option<Value>> {
    if paths.len() > MAX_PACKS {
        return Err(invalid("Too many enabled data packs"));
    }
    let mut inputs = Inputs::default();
    let mut budget = MAX_JSON_BYTES;
    for file in paths {
        inputs
            .add(file, version, &mut budget)
            .map_err(|error| invalid(format!("{} — {error}", file.display())))?;
    }
    inputs.snapshot(version, dimensions)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/seed_map/src/data_packs/resources.rs"]
mod tests;
