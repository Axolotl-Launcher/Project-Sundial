// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn sponge_entry_data(compound: &NbtCompound) -> NbtCompound {
    let mut data = compound.compound("Data").cloned().unwrap_or_default();
    if let Ok(id) = compound.text("Id") {
        data.put("id", id);
    }
    data
}

pub(super) fn position_as_block(position: PreservedPosition) -> [i32; 3] {
    match position {
        PreservedPosition::FlatBlock(values) | PreservedPosition::ArrayBlock(values) => values,
        PreservedPosition::Point(values) => values.map(|value| value.floor() as i32),
    }
}

pub(super) fn sponge_block_entities_to_litematic(
    session: &PreviewSession,
    region: &SessionRegion,
    preserved: &SpongePreserved,
) -> NbtList {
    let mut output = NbtList::new();
    for entry in &preserved.block_entities {
        let NbtTag::Compound(compound) = entry else {
            continue;
        };
        let Some(position) = preserved_entry_position(compound) else {
            continue;
        };
        // Some writers store `Pos` as a list of numbers instead of an int
        // array. Accepting either shape keeps the payload instead of dropping
        // the whole block entity, which would lose its container contents.
        let block = position_as_block(position);
        let mut data = sponge_entry_data(compound);
        for (axis, key) in ["x", "y", "z"].into_iter().enumerate() {
            data.put(
                key,
                session.manifest.min[axis] + block[axis] - region.manifest.min[axis],
            );
        }
        output.push_tag(data);
    }
    output
}

pub(super) fn sponge_entities_to_litematic(
    session: &PreviewSession,
    region: &SessionRegion,
    preserved: &SpongePreserved,
) -> NbtList {
    let mut output = NbtList::new();
    for entry in &preserved.entities {
        let NbtTag::Compound(compound) = entry else {
            continue;
        };
        let Some(position) = preserved_entry_position(compound) else {
            continue;
        };
        // A block-space position is turned into the centre of its cell so the
        // entity is not dropped just because its `Pos` was written as numbers.
        let point = match position {
            PreservedPosition::Point(values) => values,
            PreservedPosition::FlatBlock(values) | PreservedPosition::ArrayBlock(values) => [
                f64::from(values[0]) + 0.5,
                f64::from(values[1]),
                f64::from(values[2]) + 0.5,
            ],
        };
        let mut data = sponge_entry_data(compound);
        let mut list = NbtList::new();
        for (axis, value) in point.into_iter().enumerate() {
            list.push_tag(
                f64::from(session.manifest.min[axis]) + value
                    - f64::from(region.manifest.min[axis]),
            );
        }
        data.put("Pos", list);
        output.push_tag(data);
    }
    output
}

pub(super) fn sponge_entry_from_litematic(
    compound: &NbtCompound,
    position: PreservedPosition,
) -> NbtCompound {
    let mut data = compound.clone();
    for key in ["x", "y", "z", "Pos"] {
        data.remove(key);
    }
    let id = data.text("id").unwrap_or("minecraft:unknown").to_string();
    let mut entry = NbtCompound::new();
    match position {
        PreservedPosition::Point(values) => {
            let mut list = NbtList::new();
            for value in values {
                list.push_tag(value);
            }
            entry.put("Pos", list);
        }
        PreservedPosition::FlatBlock(values) | PreservedPosition::ArrayBlock(values) => {
            entry.put("Pos", int_array(values.to_vec()));
        }
    }
    entry.put("Id", id.as_str());
    entry.put("Data", data);
    entry
}

pub(super) fn litematic_block_entities_to_sponge(session: &PreviewSession) -> NbtList {
    let mut output = NbtList::new();
    for region in &session.regions {
        let Some(original) = session.litematic_region(&region.manifest.name) else {
            continue;
        };
        let Ok(entries) = original.list("TileEntities") else {
            continue;
        };
        for entry in entries {
            convert_tile(entry, region, session, &mut output);
        }
    }
    output
}

pub(super) fn litematic_entities_to_sponge(session: &PreviewSession) -> NbtList {
    let mut output = NbtList::new();
    for region in &session.regions {
        let Some(original) = session.litematic_region(&region.manifest.name) else {
            continue;
        };
        let Ok(entries) = original.list("Entities") else {
            continue;
        };
        for entry in entries {
            convert_entity(entry, region, session, &mut output);
        }
    }
    output
}

pub(super) fn export_sponge_v3(session: &PreviewSession) -> Result<Vec<u8>, String> {
    let dimensions = session.manifest.size;
    validate_dimensions(dimensions)?;
    let (palette, block_data) = encode_sponge_blocks(session);
    // A Sponge source keeps everything the preview does not edit; a Litematic
    // source has to be converted entry by entry.
    let preserved = session.sponge_preserved();
    let mut preserved_schematic = preserved.map(SpongePreserved::schematic);
    let mut blocks = preserved_schematic
        .as_ref()
        .and_then(|schematic| schematic.compound("Blocks").cloned().ok())
        .unwrap_or_default();
    blocks.put("Palette", palette);
    blocks.put("PaletteMax", session.manifest.palette.len() as i32);
    blocks.put("Data", byte_array(block_data));
    if let Some(preserved) = preserved {
        blocks.put("BlockEntities", preserved.block_entities.clone());
    } else if session.litematic_root().is_some() {
        blocks.put("BlockEntities", litematic_block_entities_to_sponge(session));
    }
    let mut metadata = session.source_metadata().unwrap_or_default();
    metadata.put(
        "Name",
        session
            .manifest
            .name
            .as_deref()
            .unwrap_or(&session.manifest.file_name),
    );
    if let Some(author) = &session.manifest.author {
        metadata.put("Author", author.as_str());
    }
    let mut schematic = preserved_schematic.take().unwrap_or_default();
    schematic.put("Version", 3i32);
    schematic.put(
        "DataVersion",
        session.manifest.data_version.unwrap_or_default(),
    );
    schematic.put("Width", dimensions[0] as i16);
    schematic.put("Height", dimensions[1] as i16);
    schematic.put("Length", dimensions[2] as i16);
    schematic.put("Offset", int_array(session.manifest.min.to_vec()));
    schematic.put("Metadata", metadata);
    schematic.put("Blocks", blocks);
    if let Some(preserved) = preserved {
        schematic.put("Entities", preserved.entities.clone());
    } else if session.litematic_root().is_some() {
        schematic.put("Entities", litematic_entities_to_sponge(session));
    }
    // A version 3 source may carry tags next to `Schematic`, and those have to
    // survive the round trip. A version 2 source is rebuilt from an empty root
    // so its top level block data and `Version` cannot leak into a version 3
    // file.
    let mut root = preserved
        .filter(|preserved| preserved.root.compound("Schematic").is_ok())
        .map(|preserved| preserved.root.clone())
        .unwrap_or_default();
    root.put("Schematic", schematic);
    encode_root(&root, "Schematic")
}
fn encode_sponge_blocks(session: &PreviewSession) -> (NbtCompound, Vec<i8>) {
    let mut palette = NbtCompound::new();
    for (i, state) in session.manifest.palette.iter().enumerate() {
        palette.put(state.key(), i as i32);
    }
    let mut data = Vec::new();
    for p in positions(session.manifest.min, session.manifest.max) {
        let index = session
            .regions
            .iter()
            .rev()
            .map(|r| r.block_at(p))
            .find(|&v| v != 0)
            .unwrap_or(0);
        write_varint(index, &mut data);
    }
    (palette, data)
}
fn convert_tile(
    entry: &NbtTag,
    region: &SessionRegion,
    session: &PreviewSession,
    output: &mut NbtList,
) {
    let NbtTag::Compound(compound) = entry else {
        return;
    };
    let Some(position) = preserved_entry_position(compound) else {
        return;
    };
    let block = position_as_block(position);
    let mut moved = [0i32; 3];
    for axis in 0..3 {
        moved[axis] = region.manifest.min[axis] + block[axis] - session.manifest.min[axis];
    }
    output.push_tag(sponge_entry_from_litematic(
        compound,
        PreservedPosition::ArrayBlock(moved),
    ));
}

fn convert_entity(
    entry: &NbtTag,
    region: &SessionRegion,
    session: &PreviewSession,
    output: &mut NbtList,
) {
    let NbtTag::Compound(compound) = entry else {
        return;
    };
    let Some(position) = preserved_entry_position(compound) else {
        return;
    };
    let point = match position {
        PreservedPosition::Point(values) => values,
        PreservedPosition::FlatBlock(values) | PreservedPosition::ArrayBlock(values) => [
            f64::from(values[0]) + 0.5,
            f64::from(values[1]),
            f64::from(values[2]) + 0.5,
        ],
    };
    let moved = std::array::from_fn(|axis| {
        f64::from(region.manifest.min[axis]) + point[axis] - f64::from(session.manifest.min[axis])
    });
    output.push_tag(sponge_entry_from_litematic(
        compound,
        PreservedPosition::Point(moved),
    ));
}

fn validate_dimensions(dimensions: [u32; 3]) -> Result<(), String> {
    if dimensions
        .iter()
        .any(|value| *value == 0 || *value > i16::MAX as u32)
    {
        return Err("Sponge export supports dimensions between 1 and 32767 blocks".to_string());
    }
    validate_volume(dimensions)?;

    Ok(())
}
