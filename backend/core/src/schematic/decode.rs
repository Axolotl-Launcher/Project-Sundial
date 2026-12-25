// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn parse_schematic(
    path: &Path,

    cancellation: Option<&AtomicBool>,
) -> Result<PreviewSession, String> {
    ensure_not_cancelled(cancellation)?;
    let metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_FILE_SIZE {
        return Err("The schematic is larger than the 256 MiB limit".to_string());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE_SIZE + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_SIZE {
        return Err("File exceeds 256 MiB".into());
    }
    ensure_not_cancelled(cancellation)?;
    let root = read_root(&bytes)?;
    ensure_not_cancelled(cancellation)?;
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("schematic")
        .to_string();
    if root.compound("Regions").is_ok() {
        parse_litematic(
            root,
            path.to_string_lossy().to_string(),
            file_name,
            cancellation,
        )
    } else {
        parse_sponge(
            root,
            path.to_string_lossy().to_string(),
            file_name,
            cancellation,
        )
    }
}

pub(super) fn read_root(bytes: &[u8]) -> Result<NbtCompound, String> {
    let mut decoded = Vec::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut reader = GzDecoder::new(bytes).take(MAX_DECOMPRESSED_SIZE + 1);
        reader
            .read_to_end(&mut decoded)
            .map_err(|error| format!("Unable to decompress schematic: {error}"))?;
        if decoded.len() as u64 > MAX_DECOMPRESSED_SIZE {
            return Err("The decompressed schematic exceeds the 512 MiB limit".to_string());
        }
    } else {
        decoded.extend_from_slice(bytes);
    }
    fastnbt::from_bytes(&decoded).map_err(|error| format!("Unable to read schematic NBT: {error}"))
}

pub(super) fn parse_litematic(
    root: NbtCompound,
    source_path: String,
    file_name: String,

    cancellation: Option<&AtomicBool>,
) -> Result<PreviewSession, String> {
    let format_version = root.int("Version").unwrap_or(0);
    if !(4..=7).contains(&format_version) {
        return Err(format!(
            "Unsupported Litematic format version {format_version}"
        ));
    }
    let data_version = root.int("MinecraftDataVersion").ok();
    let metadata = root.compound("Metadata").ok();
    let name = metadata
        .and_then(|value| value.text("Name").ok())
        .map(str::to_string);
    let description = metadata
        .and_then(|value| value.text("Description").ok())
        .map(str::to_string);
    let author = metadata
        .and_then(|value| value.text("Author").ok())
        .map(str::to_string);
    let created_at = metadata.and_then(|value| value.long("TimeCreated").ok());
    let modified_at = metadata.and_then(|value| value.long("TimeModified").ok());
    let regions = root
        .compound("Regions")
        .map_err(|_| "Litematic has no Regions compound".to_string())?;
    let regions = validate_litematic_regions(regions)?;
    let mut builder = SessionBuilder::new();
    let mut entity_count = 0;
    let mut block_entity_count = 0;
    for header in regions {
        ensure_not_cancelled(cancellation)?;
        entity_count += nbt_list_len(header.region, "Entities") as u64;
        block_entity_count += nbt_list_len(header.region, "TileEntities") as u64;
        let session_region = decode_region(&mut builder, header, cancellation)?;
        builder.finish_region(session_region);
    }
    let mut session = builder.finish(ManifestMetadata {
        source_path,

        file_name,
        format: "litematic".to_string(),
        format_version,
        data_version,
        name,
        description,
        author,
        created_at,
        modified_at,
        entity_count,
        block_entity_count,
    })?;
    let preserved = PreservedSchematic::Litematic(Arc::new(preserved_litematic_root(root)));
    ensure_preserved_within_budget(&preserved)?;
    session.preserved = Some(preserved);
    Ok(session)
}

/// Strips the two region keys that every export regenerates from the session,
/// so retaining the original NBT does not duplicate the block array.
pub(super) fn preserved_litematic_root(mut root: NbtCompound) -> NbtCompound {
    let Ok(regions) = root.compound_mut("Regions") else {
        return root;
    };
    for tag in regions.values_mut() {
        let NbtTag::Compound(region) = tag else {
            continue;
        };
        region.remove("BlockStatePalette");
        region.remove("BlockStates");
    }
    root
}

#[derive(Debug)]
pub(super) struct RegionHeader<'a> {
    index: usize,
    region_name: &'a str,
    region: &'a NbtCompound,
    position: [i32; 3],
    size: [u32; 3],
    min: [i32; 3],
    volume: usize,
}

/// The combined volume must fit before the first block stream is expanded.
pub(super) fn validate_litematic_regions(
    regions: &NbtCompound,
) -> Result<Vec<RegionHeader<'_>>, String> {
    if regions.len() > 4096 {
        return Err("Schematic exceeds the 4096 region limit".into());
    }
    let mut headers = Vec::with_capacity(regions.len());
    let mut declared_volume = 0;
    for (index, (region_name, tag)) in regions.iter().enumerate() {
        let NbtTag::Compound(region) = tag else {
            continue;
        };
        let position = compound_vec3(
            region
                .compound("Position")
                .map_err(|_| format!("Region {region_name} has no Position"))?,
        )?;
        let signed_size = compound_vec3(
            region
                .compound("Size")
                .map_err(|_| format!("Region {region_name} has no Size"))?,
        )?;
        let size = signed_size.map(i32::unsigned_abs);
        let volume = validate_volume(size)?;
        let (min, _) = signed_region_bounds(position, signed_size)?;
        declared_volume = add_region_volume(declared_volume, volume)?;
        headers.push(RegionHeader {
            index,
            region_name,
            region,
            position,
            size,
            min,
            volume,
        });
    }
    Ok(headers)
}

fn decode_region(
    builder: &mut SessionBuilder,
    header: RegionHeader<'_>,
    cancellation: Option<&AtomicBool>,
) -> Result<SessionRegion, String> {
    let RegionHeader {
        index,
        region_name,
        region,
        position,
        size,
        min,
        volume,
    } = header;
    let palette_list = region
        .list("BlockStatePalette")
        .map_err(|_| format!("Region {region_name} has no block palette"))?;
    let local_palette = parse_litematic_palette(palette_list)?;
    validate_palette_size(local_palette.len())?;
    let local_to_global = palette_indices(builder, &local_palette);
    let packed = region
        .longs("BlockStates")
        .map_err(|_| format!("Region {region_name} has no BlockStates"))?;
    let bits = if local_palette.len() <= 1 {
        2
    } else {
        ((usize::BITS - (local_palette.len() - 1).leading_zeros()) as usize).max(2)
    };
    let required_longs = (volume * bits).div_ceil(64);
    if packed.len() < required_longs {
        return Err(format!("Region {region_name} has truncated block data"));
    }
    let mut session_region = builder.new_region(
        format!("region-{index}"),
        region_name.to_string(),
        position,
        size,
        min,
    )?;
    // BlockStates always starts at the minimum corner, even when Size is negative.
    for block_index in 0..volume {
        if block_index % CHUNK_VOLUME == 0 {
            ensure_not_cancelled(cancellation)?;
        }
        let palette_index = unpack_litematic_value(packed, block_index, bits) as usize;
        let global_index = *local_to_global.get(palette_index).ok_or_else(|| {
            format!("Region {region_name} references palette entry {palette_index}")
        })?;
        if global_index != 0 {
            let x = block_index % size[0] as usize;
            let z = (block_index / size[0] as usize) % size[2] as usize;
            let y = block_index / (size[0] as usize * size[2] as usize);
            builder.insert_block(
                &mut session_region,
                litematic_block_position(min, [x, y, z]),
                global_index,
            )?;
        }
    }

    Ok(session_region)
}
