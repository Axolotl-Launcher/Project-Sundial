// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn litematic_vec3(values: [i32; 3]) -> NbtCompound {
    let mut compound = NbtCompound::new();
    compound.put("x", values[0]);
    compound.put("y", values[1]);
    compound.put("z", values[2]);
    compound
}

pub(super) fn litematic_palette_entry(state: &PreviewBlockState) -> NbtCompound {
    let mut entry = NbtCompound::new();
    entry.put("Name", state.name.as_str());
    if !state.properties.is_empty() {
        let mut properties = NbtCompound::new();
        for (key, value) in &state.properties {
            properties.put(key.as_str(), value.as_str());
        }
        entry.put("Properties", properties);
    }
    entry
}

pub(super) fn pack_litematic_values(values: &[u32], bits: usize) -> Vec<i64> {
    let mut packed = vec![0u64; (values.len() * bits).div_ceil(64)];
    let mask = (1u64 << bits) - 1;
    for (index, value) in values.iter().copied().enumerate() {
        let bit_index = index * bits;
        let start = bit_index / 64;
        let offset = bit_index % 64;
        let value = (value as u64) & mask;
        packed[start] |= value << offset;
        if offset + bits > 64 {
            packed[start + 1] |= value >> (64 - offset);
        }
    }
    packed.into_iter().map(|value| value as i64).collect()
}

pub(super) fn export_litematic(session: &PreviewSession) -> Result<Vec<u8>, String> {
    let mut regions = NbtCompound::new();
    let mut total_volume = 0;
    for region in &session.regions {
        let region_volume = validate_volume(region.manifest.size)?;
        total_volume = add_region_volume(total_volume, region_volume)?;
        let exported_region = export_region(session, region, region_volume);
        regions.put(region.manifest.name.as_str(), exported_region);
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or_default();
    let mut metadata = session.source_metadata().unwrap_or_default();
    metadata.put(
        "Name",
        session
            .manifest
            .name
            .as_deref()
            .unwrap_or(&session.manifest.file_name),
    );
    metadata.put(
        "Author",
        session
            .manifest
            .author
            .as_deref()
            .unwrap_or(crate::BRAND_NAME),
    );
    metadata.put(
        "Description",
        session.manifest.description.as_deref().unwrap_or_default(),
    );
    metadata.put("RegionCount", session.regions.len() as i32);
    metadata.put("TimeCreated", session.manifest.created_at.unwrap_or(now));
    metadata.put("TimeModified", now);
    metadata.put("TotalBlocks", session.manifest.block_count as i64);
    metadata.put("TotalVolume", total_volume as i64);
    metadata.put(
        "EnclosingSize",
        litematic_vec3(session.manifest.size.map(|value| value as i32)),
    );

    let mut root = session.litematic_root().cloned().unwrap_or_default();
    if session.litematic_root().is_none() {
        root.put("Version", 6i32);
        root.put("SubVersion", 1i32);
    }
    if let Some(data_version) = session.manifest.data_version {
        root.put("MinecraftDataVersion", data_version);
    } else if session.litematic_root().is_none() {
        root.put("MinecraftDataVersion", 0i32);
    }
    root.put("Metadata", metadata);
    root.put("Regions", regions);
    encode_root(&root, "Litematic")
}

fn export_region(
    session: &PreviewSession,
    region: &SessionRegion,
    region_volume: usize,
) -> NbtCompound {
    let mut local_palette = vec![0u32];
    let mut local_lookup = HashMap::from([(0u32, 0u32)]);
    let mut block_states = Vec::with_capacity(region_volume);
    for position in positions(region.manifest.min, region.manifest.max) {
        let global_index = region.block_at(position);
        let local_index = local_lookup.entry(global_index).or_insert_with(|| {
            let i = local_palette.len() as u32;
            local_palette.push(global_index);
            i
        });
        block_states.push(*local_index);
    }
    let mut palette = NbtList::new();
    for global_index in local_palette {
        palette.push_tag(litematic_palette_entry(
            &session.manifest.palette[global_index as usize],
        ));
    }
    let bits = if palette.len() <= 1 {
        2
    } else {
        ((usize::BITS - (palette.len() - 1).leading_zeros()) as usize).max(2)
    };
    let original = session.litematic_region(&region.manifest.name);
    let mut exported_region = original.cloned().unwrap_or_default();
    // The block array always starts at the minimum corner, so the region
    // geometry is normalised to it exactly like the rebuilt block data.
    exported_region.put("Position", litematic_vec3(region.manifest.min));
    exported_region.put(
        "Size",
        litematic_vec3(region.manifest.size.map(|value| value as i32)),
    );
    exported_region.put("BlockStatePalette", palette);
    exported_region.put(
        "BlockStates",
        long_array(pack_litematic_values(&block_states, bits)),
    );
    if original.is_none() {
        // A region rebuilt from a Sponge source has no Litematic NBT of its
        // own, and Litematica reads these lists unconditionally.
        for key in [
            "Entities",
            "TileEntities",
            "PendingBlockTicks",
            "PendingFluidTicks",
        ] {
            exported_region.put(key, NbtList::new());
        }
    }
    if let Some(preserved) = session.sponge_preserved() {
        exported_region.put(
            "TileEntities",
            sponge_block_entities_to_litematic(session, region, preserved),
        );
        exported_region.put(
            "Entities",
            sponge_entities_to_litematic(session, region, preserved),
        );
    }

    exported_region
}
