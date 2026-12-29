// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Decode only the bounds and named anchors needed by a starting pool.

use super::{Layer, MAX_TEMPLATE_NBT_BYTES, bounded, invalid};
use flate2::read::GzDecoder;
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, io};

#[derive(Deserialize)]
struct Size {
    size: [i32; 3],
}

#[derive(Deserialize)]
struct Template {
    blocks: Vec<Block>,
}

#[derive(Deserialize)]
struct Block {
    pos: [i32; 3],
    nbt: Option<Jigsaw>,
}

#[derive(Deserialize)]
struct Jigsaw {
    name: Option<String>,
}

pub(super) fn template(bytes: Vec<u8>, named: bool, budget: &mut usize) -> io::Result<Value> {
    // A small gzip file can describe a large volume of repeated block records.
    let limit = (*budget).min(MAX_TEMPLATE_NBT_BYTES);
    let raw = if bytes.starts_with(&[0x1f, 0x8b]) {
        bounded(GzDecoder::new(&bytes[..]), limit)?
    } else if bytes.len() <= limit {
        bytes
    } else {
        return Err(invalid("Structure templates exceed the size limit"));
    };
    *budget -= raw.len();
    let size = fastnbt::from_bytes::<Size>(&raw)
        .map_err(io::Error::other)?
        .size;
    if !named {
        return Ok(serde_json::json!(size));
    }
    let template = fastnbt::from_bytes::<Template>(&raw).map_err(io::Error::other)?;
    let mut anchors = BTreeMap::new();
    for block in template.blocks {
        if let Some(name) = block.nbt.and_then(|nbt| nbt.name) {
            anchors.entry(name).or_insert(block.pos);
        }
    }
    Ok(serde_json::json!({"size": size, "jigsaws": anchors}))
}

fn path(id: &str, registry: &str, extension: &str) -> String {
    let (ns, id) = id.split_once(':').unwrap_or(("minecraft", id));
    format!("data/{ns}/{registry}/{id}.{extension}")
}

// Replacing a starting pool does not require a structure JSON in the
// same pack. Only these vanilla pools can be roots in the native engine.
fn vanilla_root(key: &str) -> Option<bool> {
    let name = key
        .strip_prefix("data/minecraft/worldgen/template_pool/")?
        .strip_suffix(".json")?;
    match name {
        "ancient_city/city_center" => Some(true),
        "trail_ruins/tower"
        | "trial_chambers/chamber/end"
        | "bastion/starts"
        | "pillager_outpost/base_plates" => Some(false),
        _ if name.starts_with("village/") && name.ends_with("/town_centers") => Some(false),
        _ if name.starts_with("abandoned_camp/tent/") => Some(false),
        _ => None,
    }
}

// Only load vanilla start templates here. A pack may replace their NBT
// without defining a pool or structure of its own.
fn builtin_template(name: &str) -> Option<bool> {
    match name {
        "bastion/units/air_base"
        | "bastion/hoglin_stable/air_base"
        | "bastion/treasure/big_air_full"
        | "bastion/bridge/starting_pieces/entrance_base"
        | "pillager_outpost/base_plate" => Some(false),
        _ if name.starts_with("ancient_city/city_center/city_center_") => Some(true),
        _ if name.starts_with("village/") && name.contains("/town_centers/") => Some(false),
        _ if name.starts_with("trial_chambers/corridor/end_")
            || name.starts_with("trail_ruins/tower/tower_")
            || name.starts_with("abandoned_camp/tent/") =>
        {
            Some(false)
        }
        _ => None,
    }
}

pub(super) fn roots<'a>(
    layers: &[Layer],
    registry: &str,
    templates: impl Iterator<Item = &'a String>,
) -> BTreeMap<String, bool> {
    // Only the highest-priority definition of a structure or pool is active.
    let active: BTreeMap<_, _> = layers.iter().flatten().collect();
    let mut pools = BTreeMap::<String, bool>::new();
    for (key, value) in &active {
        if let Some(named) = vanilla_root(key) {
            *pools.entry((*key).clone()).or_default() |= named;
        }
        if !key.contains("/worldgen/structure/") {
            continue;
        }
        let Some(id) = value["start_pool"].as_str() else {
            continue;
        };
        let key = path(id, "worldgen/template_pool", "json");
        *pools.entry(key).or_default() |= value["start_jigsaw_name"].is_string();
    }
    let mut names = BTreeMap::<String, bool>::new();
    let prefix = format!("data/minecraft/{registry}/");
    for key in templates {
        if let Some(name) = key
            .strip_prefix(&prefix)
            .and_then(|s| s.strip_suffix(".nbt"))
            && let Some(named) = builtin_template(name)
        {
            names.insert(key.clone(), named);
        }
    }
    for (key, named) in pools {
        let Some(elements) = active
            .get(&key)
            .and_then(|pool| pool["elements"].as_array())
        else {
            continue;
        };
        let locations = elements
            .iter()
            .filter_map(|entry| entry["element"]["location"].as_str());
        for location in locations {
            *names.entry(path(location, registry, "nbt")).or_default() |= named;
        }
    }
    names
}
