// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Index packs in place. Archive entries never become filesystem paths.
//! Only the templates reachable from a start pool need NBT metadata.

mod source;
mod templates;

use super::invalid;
use axlauncher_worker::seed_map::MAX_SNAPSHOT_BYTES;
use serde_json::{Map, Value};
use source::{Source, bounded, safe_path};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
};
use templates::{roots, template};

const MIB: usize = 1024 * 1024;
/// Maximum number of enabled data packs per map.
const MAX_PACKS: usize = 64;
/// Maximum number of version-specific overlays declared by one data pack.
const MAX_OVERLAYS: usize = 64;
/// Maximum number of resource layers accepted by a native profile.
const MAX_LAYERS: usize = 256;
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

struct Pack<'a> {
    file: &'a Path,
    source: Source,
    names: BTreeSet<String>,
    overlay_names: Vec<Value>,
}

impl<'a> Pack<'a> {
    fn open(
        file: &'a Path,
        count: &mut usize,
        budget: &mut usize,
        selectors: &mut Vec<Value>,
    ) -> io::Result<Self> {
        let (mut source, names) = Source::open(file, count)?;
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
        let overlay_names = index_overlays(meta, selectors)?;
        Ok(Self {
            file,
            source,
            names,
            overlay_names,
        })
    }
}

fn index_overlays(mut meta: Value, selectors: &mut Vec<Value>) -> io::Result<Vec<Value>> {
    if meta.get("filter").is_some() {
        return Err(invalid("Data pack resource filters are unsupported"));
    }
    let Some(entries) = meta.get_mut("overlays").and_then(|v| v.get_mut("entries")) else {
        return Ok(Vec::new());
    };
    let entries = entries
        .as_array_mut()
        .ok_or_else(|| invalid("Invalid overlay list"))?;
    if entries.len() > MAX_OVERLAYS {
        return Err(invalid("Too many data pack overlays"));
    }
    let mut overlay_names = Vec::with_capacity(entries.len());
    for mut entry in entries.drain(..) {
        let directory = entry.as_object_mut().and_then(|v| v.remove("directory"));
        overlay_names.push(directory.unwrap_or_default());
        selectors.push(entry);
    }
    Ok(overlay_names)
}

#[derive(serde::Deserialize)]
pub(super) struct Layout {
    registry: String,
    active: Vec<Option<bool>>,
}

pub(super) struct Index<'a> {
    packs: Vec<Pack<'a>>,
    budget: usize,
}

// Hold the indexed archives open so the selected entries come from the same
// files as their metadata. Only format selectors go to cubiomes.
pub(super) fn index(
    paths: &[PathBuf],
    version: i32,
    release: i32,
) -> io::Result<(Index<'_>, Option<Value>)> {
    if paths.len() > MAX_PACKS {
        return Err(invalid("Too many enabled data packs"));
    }
    let mut budget = MAX_JSON_BYTES;
    let mut count = 0;
    let mut selectors = Vec::new();
    let mut packs = Vec::new();
    for path in paths {
        let pack = Pack::open(path, &mut count, &mut budget, &mut selectors)
            .map_err(|error| invalid(format!("{} — {error}", path.display())))?;
        packs.push(pack);
    }
    let files = Index { packs, budget };
    if selectors.is_empty()
        && !files
            .packs
            .iter()
            .any(|p| p.names.iter().any(|n| n.ends_with(".nbt")))
    {
        return Ok((files, None));
    }
    let mut request = serde_json::json!({
        "op":"data_pack_layout", "version":version, "release":release, "dimension":0, "seed":"0"
    });
    request["overlays"] = Value::Array(selectors);
    if serde_json::to_vec(&request)?.len() > MAX_SNAPSHOT_BYTES {
        return Err(invalid("Data pack overlay metadata exceeds the size limit"));
    }
    Ok((files, Some(request)))
}

impl Index<'_> {
    pub(super) fn read(
        mut self,
        layout: Option<Layout>,
        dimensions: Option<Value>,
    ) -> io::Result<Option<Value>> {
        let mut inputs = Inputs::default();
        let mut active = layout.iter().flat_map(|l| l.active.iter().copied());
        for pack in self.packs {
            let file = pack.file;
            inputs
                .add(pack, &mut active, &mut self.budget)
                .map_err(|error| invalid(format!("{} — {error}", file.display())))?;
        }
        if active.next().is_some() {
            return Err(invalid("Unexpected overlay response length"));
        }
        if let Some(layout) = &layout {
            inputs.read_templates(&layout.registry)?;
        }
        inputs.snapshot(dimensions)
    }
}

fn active_roots<'a>(
    overlay_names: &'a [Value],
    active: &mut impl Iterator<Item = Option<bool>>,
) -> io::Result<Vec<&'a str>> {
    let mut roots = vec![""];
    for directory in overlay_names {
        let selected = active
            .next()
            .ok_or_else(|| invalid("Missing overlay response"))?
            .ok_or_else(|| invalid("Invalid data pack overlay format"))?;
        if !selected {
            continue;
        }
        let name = directory
            .as_str()
            .filter(|name| safe_path(name) && !name.contains('/'))
            .ok_or_else(|| invalid("Invalid overlay directory"))?;
        roots.push(name);
    }
    Ok(roots)
}

#[derive(Default)]
struct Inputs {
    sources: Vec<Source>,
    layers: Vec<Layer>,
    templates: Templates,
}

impl Inputs {
    fn add(
        &mut self,
        mut pack: Pack<'_>,
        active: &mut impl Iterator<Item = Option<bool>>,
        budget: &mut usize,
    ) -> io::Result<()> {
        for name in active_roots(&pack.overlay_names, active)? {
            self.read_layer(&mut pack.source, &pack.names, name, budget)?;
        }
        self.sources.push(pack.source);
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

    fn read_templates(&mut self, registry: &str) -> io::Result<()> {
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

    fn snapshot(self, dimensions: Option<Value>) -> io::Result<Option<Value>> {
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
        } else if tail.ends_with(".nbt") {
            templates.insert(key, (index, name.clone()));
        }
    }
    Ok(layer)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/seed_map/src/data_packs/resources.rs"]
mod tests;
