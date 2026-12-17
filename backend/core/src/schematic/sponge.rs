// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn parse_sponge(
    root: NbtCompound,
    source_path: String,
    file_name: String,

    cancellation: Option<&AtomicBool>,
) -> Result<PreviewSession, String> {
    let mut root = normalize_root(root);
    let schematic = root
        .compound("Schematic")
        .map_err(|_| "Missing Sponge schematic")?;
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
    let block_container = schematic
        .compound("Blocks")
        .map_err(|_| "Sponge schematic has no Blocks compound")?;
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
    let (entities, block_entities) = sponge_lists(
        root.compound_mut("Schematic")
            .map_err(|_| "Missing Sponge schematic")?,
    );
    let preserved = PreservedSchematic::Sponge(Arc::new(SpongePreserved {
        root,
        entities,
        block_entities,
    }));
    ensure_preserved_within_budget(&preserved)?;
    session.preserved = Some(preserved);
    Ok(session)
}

#[axlauncher_attributes::compat(
    reason = "Sponge v2 stores its palette, data and flat entries at the root",
    remove_when = "The workshop drops Sponge v2 import support"
)]
fn normalize_root(mut root: NbtCompound) -> NbtCompound {
    if !root.contains_key("Schematic") {
        root = NbtCompound::from([("Schematic".to_owned(), NbtTag::Compound(root))]);
    }
    let Ok(schematic) = root.compound_mut("Schematic") else {
        return root;
    };
    if schematic.int("Version") != Ok(2) {
        return root;
    }
    let mut blocks = NbtCompound::new();
    for key in ["Palette", "PaletteMax", "BlockData", "Data"] {
        if let Some(tag) = schematic.remove(key) {
            blocks.put(key, tag);
        }
    }
    let entities = wrap_entries(take_nbt_list(schematic, "Entities"));
    let tiles = wrap_entries(take_nbt_list(schematic, "BlockEntities"));
    blocks.put("BlockEntities", tiles);
    schematic.put("Entities", entities);
    schematic.put("Blocks", blocks);
    root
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

fn wrap_entries(entries: NbtList) -> NbtList {
    let mut output = NbtList::new();
    for entry in entries {
        let NbtTag::Compound(mut data) = entry else {
            continue;
        };
        let mut wrapped = NbtCompound::new();
        if let Some(pos) = data.remove("Pos") {
            wrapped.put("Pos", pos);
        }
        let id = data.text("Id").unwrap_or("minecraft:unknown").to_owned();
        data.remove("Id");
        data.put("id", id.as_str());
        wrapped.put("Id", id.as_str());
        wrapped.put("Data", data);
        output.push_tag(wrapped);
    }
    output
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
            builder.insert_block(
                &mut region,
                [
                    offset[0] + x as i32,
                    offset[1] + y as i32,
                    offset[2] + z as i32,
                ],
                global_index,
            )?;
        }
    }
    builder.finish_region(region);

    Ok(builder)
}
fn sponge_lists(schematic: &mut NbtCompound) -> (NbtList, NbtList) {
    let entities = take_nbt_list(schematic, "Entities");
    strip_sponge_block_data(schematic);
    let Some(blocks) = schematic.compound_mut("Blocks").ok() else {
        return (entities, NbtList::new());
    };
    let entries = take_nbt_list(blocks, "BlockEntities");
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
