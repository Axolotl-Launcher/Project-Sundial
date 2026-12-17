// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn parse_sponge(
    root: NbtCompound,
    source_path: String,
    file_name: String,

    cancellation: Option<&AtomicBool>,
) -> Result<PreviewSession, String> {
    let schematic = root.compound("Schematic").unwrap_or(&root);
    let format_version = schematic
        .int("Version")
        .map_err(|_| "This is not a supported Sponge schematic".to_string())?;
    if !matches!(format_version, 2 | 3) {
        return Err(format!(
            "Unsupported Sponge schematic version {format_version}"
        ));
    }
    let size = sponge_size(schematic)?;
    let offset = schematic
        .ints("Offset")
        .ok()
        .filter(|value| value.len() >= 3)
        .map(|value| [value[0], value[1], value[2]])
        .unwrap_or([0, 0, 0]);
    let block_container = if format_version == 3 {
        schematic
            .compound("Blocks")
            .map_err(|_| "Sponge v3 schematic has no Blocks compound".to_string())?
    } else {
        schematic
    };
    let local_palette = sponge_palette(block_container)?;
    let builder = sponge_blocks(block_container, local_palette, size, offset, cancellation)?;
    let metadata = schematic.compound("Metadata").ok();
    let mut session = builder.finish(ManifestMetadata {
        source_path,

        file_name,
        format: format!("schem_v{format_version}"),
        format_version,
        data_version: schematic.int("DataVersion").ok(),
        name: metadata
            .and_then(|value| value.text("Name").ok())
            .map(str::to_string),
        description: metadata
            .and_then(|m| m.text("Description").ok())
            .map(str::to_owned),
        author: metadata
            .and_then(|m| m.text("Author").ok())
            .map(str::to_owned),
        created_at: metadata.and_then(|m| m.long("Date").ok()),
        modified_at: metadata.and_then(|m| m.long("TimeModified").ok()),
        entity_count: nbt_list_len(schematic, "Entities") as u64,
        block_entity_count: nbt_list_len(block_container, "BlockEntities") as u64,
    })?;
    let preserved = PreservedSchematic::Sponge(Arc::new(sponge_preserved(root, format_version)));
    ensure_preserved_within_budget(&preserved)?;
    session.preserved = Some(preserved);
    Ok(session)
}

/// Keeps the Sponge data the preview cannot edit, normalised to the version 3
/// entry shape (`{ Pos, Id, Data }`) so later exports can re-emit or convert
/// it regardless of the source version.
pub(super) fn sponge_preserved(mut root: NbtCompound, format_version: i32) -> SpongePreserved {
    // Take the entry lists out of the tree before normalising them. Cloning
    // them would hold two copies of every payload at peak, and the stripped
    // originals would be dropped immediately afterwards anyway.
    let (entities, block_entities) = if format_version == 3 {
        let schematic = root.compound_mut("Schematic").ok();
        schematic.map(sponge_lists).unwrap_or_default()
    } else {
        let entities = sponge_entity_list(take_nbt_list(&mut root, "Entities"), false);
        let blocks = sponge_block_entity_list(take_nbt_list(&mut root, "BlockEntities"), false);
        strip_sponge_block_data(&mut root);
        (entities, blocks)
    };
    SpongePreserved {
        root,
        entities,
        block_entities,
    }
}

pub(super) fn strip_sponge_block_data(compound: &mut NbtCompound) {
    for key in [
        "Palette",
        "PaletteMax",
        "BlockData",
        "Data",
        "BlockEntities",
        "Entities",
    ] {
        compound.remove(key);
    }
}

/// Removes a list from a compound, handing its entries over instead of
/// copying them.
pub(super) fn take_nbt_list(compound: &mut NbtCompound, key: &str) -> Vec<NbtTag> {
    match compound.remove(key) {
        Some(NbtTag::List(list)) => list,
        _ => Vec::new(),
    }
}

/// Normalises a version 2 entry list into the version 3 shape. Whether an
/// entry still needs wrapping is decided by the source version, not by the
/// presence of a `Data` key: a version 2 payload may carry its own `Data`
/// compound, and reading that as the version 3 wrapper would leave the rest of
/// the payload outside it and drop those fields on conversion.
pub(super) fn sponge_entity_list(entries: Vec<NbtTag>, nested: bool) -> NbtList {
    let mut output = NbtList::new();
    for entry in entries {
        let NbtTag::Compound(compound) = entry else {
            continue;
        };
        if nested {
            output.push_tag(compound);
        } else {
            output.push_tag(wrap_sponge_entry(compound, None));
        }
    }
    output
}

pub(super) fn sponge_block_entity_list(entries: Vec<NbtTag>, nested: bool) -> NbtList {
    let mut output = NbtList::new();
    for entry in entries {
        let NbtTag::Compound(compound) = entry else {
            continue;
        };
        if nested {
            output.push_tag(compound);
            continue;
        }
        let position = compound
            .ints("Pos")
            .ok()
            .filter(|value| value.len() >= 3)
            .map(|value| [value[0], value[1], value[2]]);
        output.push_tag(wrap_sponge_entry(compound, position));
    }
    output
}

/// Wraps a flat version 2 entry into the version 3 `{ Pos, Id, Data }` shape.
pub(super) fn wrap_sponge_entry(
    mut compound: NbtCompound,
    block_position: Option<[i32; 3]>,
) -> NbtCompound {
    let id = compound
        .text("Id")
        .unwrap_or("minecraft:unknown")
        .to_string();
    // A version 2 entity keeps its position as a double list, which has to be
    // read before the payload is moved into `Data`.
    let point = compound.list("Pos").ok().cloned();
    compound.remove("Pos");
    compound.remove("Id");
    compound.put("id", id.as_str());
    let mut wrapped = NbtCompound::new();
    if let Some(position) = block_position {
        wrapped.put("Pos", int_array(position.to_vec()));
    } else if let Some(point) = point {
        wrapped.put("Pos", point);
    }
    wrapped.put("Id", id.as_str());
    wrapped.put("Data", compound);
    wrapped
}

fn sponge_palette(block_container: &NbtCompound) -> Result<Vec<PreviewBlockState>, String> {
    let palette_compound = block_container
        .compound("Palette")
        .map_err(|_| "Sponge schematic has no Palette".to_string())?;
    let maximum_palette_index = palette_compound
        .values()
        .filter_map(|value| match value {
            NbtTag::Int(value) if *value >= 0 => Some(*value as usize),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    validate_palette_size(maximum_palette_index.saturating_add(1))?;
    let mut local_palette = vec![PreviewBlockState::air(); maximum_palette_index + 1];
    for (state, value) in palette_compound {
        if let NbtTag::Int(index) = value
            && *index >= 0
        {
            local_palette[*index as usize] = parse_state_string(state);
        }
    }

    Ok(local_palette)
}

fn sponge_blocks(
    block_container: &NbtCompound,
    local_palette: Vec<PreviewBlockState>,
    size: [u32; 3],
    offset: [i32; 3],
    cancellation: Option<&AtomicBool>,
) -> Result<SessionBuilder, String> {
    let mut builder = SessionBuilder::new();
    let local_to_global = palette_indices(&mut builder, &local_palette);
    let block_data = block_container
        .bytes("BlockData")
        .or(block_container.bytes("Data"))
        .map_err(|_| "Sponge schematic has no block data".to_string())?;
    let block_data_bytes = block_data
        .iter()
        .map(|value| *value as u8)
        .collect::<Vec<_>>();
    let mut bytes = block_data_bytes.as_slice();
    let mut region = builder.new_region(
        "region-0".to_string(),
        "Main".to_string(),
        offset,
        size,
        offset,
    )?;
    let total = volume(size) as usize;
    for index in 0..total {
        if index % CHUNK_VOLUME == 0 {
            ensure_not_cancelled(cancellation)?;
        }
        let palette_index = read_varint(&mut bytes)? as usize;
        let global_index = *local_to_global
            .get(palette_index)
            .ok_or_else(|| format!("Sponge schematic references palette entry {palette_index}"))?;
        if global_index != 0 {
            let x = index % size[0] as usize;
            let z = (index / size[0] as usize) % size[2] as usize;
            let y = index / (size[0] as usize * size[2] as usize);
            region.put_block(
                [
                    offset[0] + x as i32,
                    offset[1] + y as i32,
                    offset[2] + z as i32,
                ],
                global_index,
            );
            builder.record_material(global_index);
        }
    }
    builder.finish_region(region);

    Ok(builder)
}
fn sponge_lists(schematic: &mut NbtCompound) -> (NbtList, NbtList) {
    let entities = sponge_entity_list(take_nbt_list(schematic, "Entities"), true);
    strip_sponge_block_data(schematic);
    let Some(blocks) = schematic.compound_mut("Blocks").ok() else {
        return (entities, NbtList::new());
    };
    let entries = sponge_block_entity_list(take_nbt_list(blocks, "BlockEntities"), true);
    strip_sponge_block_data(blocks);
    (entities, entries)
}

fn sponge_size(schematic: &NbtCompound) -> Result<[u32; 3], String> {
    let dimensions = [
        schematic
            .short("Width")
            .map_err(|_| "Sponge schematic has no Width".to_string())? as i32,
        schematic
            .short("Height")
            .map_err(|_| "Sponge schematic has no Height".to_string())? as i32,
        schematic
            .short("Length")
            .map_err(|_| "Sponge schematic has no Length".to_string())? as i32,
    ];
    if dimensions.iter().any(|value| *value <= 0) {
        return Err("Sponge schematic dimensions must be positive".to_string());
    }
    let size = dimensions.map(|value| value as u32);
    validate_volume(size)?;

    Ok(size)
}
