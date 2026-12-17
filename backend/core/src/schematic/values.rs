// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
pub(super) fn compound_vec3(compound: &NbtCompound) -> Result<[i32; 3], String> {
    Ok([
        compound
            .int("x")
            .map_err(|_| "Missing x coordinate".to_string())?,
        compound
            .int("y")
            .map_err(|_| "Missing y coordinate".to_string())?,
        compound
            .int("z")
            .map_err(|_| "Missing z coordinate".to_string())?,
    ])
}

pub(super) fn validate_litematic_regions(regions: &NbtCompound) -> Result<(), String> {
    if regions.len() > 4096 {
        return Err("Schematic exceeds the 4096 region limit".into());
    }
    let mut declared_volume = 0u64;
    for (region_name, tag) in regions {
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
        validate_volume(size)?;
        signed_region_bounds(position, signed_size)?;
        declared_volume = declared_volume
            .checked_add(volume(size))
            .ok_or_else(|| "Schematic volume overflowed".to_string())?;
        if declared_volume > MAX_VOLUME {
            return Err(format!(
                "Schematic volume {declared_volume} exceeds the {MAX_VOLUME} block limit"
            ));
        }
    }
    Ok(())
}

pub(super) fn normalize_block_name(value: &str) -> String {
    let name = value.trim().to_ascii_lowercase();
    if name.contains(':') {
        name
    } else {
        format!("minecraft:{name}")
    }
}

pub(super) fn parse_litematic_palette(palette: &NbtList) -> Result<Vec<PreviewBlockState>, String> {
    let mut states = Vec::new();
    for tag in palette {
        let NbtTag::Compound(compound) = tag else {
            return Err("Litematic palette contains a non-compound entry".to_string());
        };
        let name = compound
            .text("Name")
            .map_err(|_| "Litematic palette entry has no Name".to_string())?
            .to_string();
        let name = normalize_block_name(&name);
        let properties = compound
            .compound("Properties")
            .ok()
            .map(|properties| {
                properties
                    .iter()
                    .filter_map(|(key, value)| match value {
                        NbtTag::String(value) => Some((key.clone(), value.clone())),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        states.push(PreviewBlockState { name, properties });
    }
    if states.is_empty() {
        return Err("Litematic palette is empty".to_string());
    }
    Ok(states)
}

pub(super) fn parse_state_string(value: &str) -> PreviewBlockState {
    let (name, properties) = value
        .split_once('[')
        .map(|(name, properties)| {
            let properties = properties
                .trim_end_matches(']')
                .split(',')
                .filter_map(|property| property.split_once('='))
                .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
                .collect();
            (name, properties)
        })
        .unwrap_or((value, BTreeMap::new()));
    PreviewBlockState {
        name: normalize_block_name(name),
        properties,
    }
}

pub(super) fn unpack_litematic_value(values: &[i64], index: usize, bits: usize) -> u64 {
    let bit_index = index * bits;
    let start = bit_index / 64;
    let offset = bit_index % 64;
    let mask = (1u64 << bits) - 1;
    if offset + bits <= 64 {
        ((values[start] as u64) >> offset) & mask
    } else {
        let low = (values[start] as u64) >> offset;
        let high = values[start + 1] as u64;
        (low | (high << (64 - offset))) & mask
    }
}

pub(super) fn litematic_block_position(min: [i32; 3], local: [usize; 3]) -> [i32; 3] {
    [
        min[0] + local[0] as i32,
        min[1] + local[1] as i32,
        min[2] + local[2] as i32,
    ]
}

pub(super) fn read_varint(bytes: &mut &[u8]) -> Result<u32, String> {
    let mut result = 0u32;
    for shift in (0..35).step_by(7) {
        let Some((&byte, remaining)) = bytes.split_first() else {
            return Err("Sponge block data is truncated".to_string());
        };
        if shift == 28 && byte > 0x0f {
            return Err("Sponge block data contains an overflowing VarInt".into());
        }
        *bytes = remaining;
        result |= ((byte & 0x7f) as u32) << shift;
        if byte & 0x80 == 0 {
            return Ok(result);
        }
    }
    Err("Sponge block data contains an invalid VarInt".to_string())
}

pub(super) fn nbt_list_len(compound: &NbtCompound, key: &str) -> usize {
    compound.list(key).map(NbtList::len).unwrap_or(0)
}

pub(super) fn volume(size: [u32; 3]) -> u64 {
    size[0] as u64 * size[1] as u64 * size[2] as u64
}

pub(super) fn signed_region_bounds(
    origin: [i32; 3],
    signed_size: [i32; 3],
) -> Result<([i32; 3], [i32; 3]), String> {
    let mut min = [0; 3];
    let mut max = [0; 3];
    for axis in 0..3 {
        let end = origin[axis]
            .checked_add(signed_size[axis])
            .and_then(|value| value.checked_sub(signed_size[axis].signum()))
            .ok_or_else(|| "Schematic region coordinates exceed supported bounds".to_string())?;
        min[axis] = origin[axis].min(end);
        max[axis] = origin[axis].max(end);
    }
    Ok((min, max))
}

pub(super) fn checked_region_max(min: [i32; 3], size: [u32; 3]) -> Result<[i32; 3], String> {
    let mut max = [0; 3];
    for axis in 0..3 {
        let offset = size[axis]
            .checked_sub(1)
            .and_then(|value| i32::try_from(value).ok())
            .ok_or_else(|| "Schematic region dimensions exceed supported bounds".to_string())?;
        max[axis] = min[axis]
            .checked_add(offset)
            .ok_or_else(|| "Schematic region coordinates exceed supported bounds".to_string())?;
    }
    Ok(max)
}

pub(super) fn validate_palette_size(size: usize) -> Result<(), String> {
    if size > MAX_PALETTE_ENTRIES {
        return Err(format!(
            "Schematic palette size {size} exceeds the {MAX_PALETTE_ENTRIES} entry limit"
        ));
    }
    Ok(())
}

pub(super) fn validate_volume(size: [u32; 3]) -> Result<(), String> {
    if size.contains(&0) {
        return Err("Schematic regions cannot have a zero dimension".to_string());
    }
    let volume = volume(size);
    if volume > MAX_VOLUME {
        return Err(format!(
            "Schematic region volume {volume} exceeds the {MAX_VOLUME} block limit"
        ));
    }
    Ok(())
}

pub(super) fn write_varint(mut value: u32, output: &mut Vec<i8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        output.push(byte as i8);
        if value == 0 {
            return;
        }
    }
}

pub(super) fn positions(min: [i32; 3], max: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (min[1]..=max[1]).flat_map(move |y| {
        (min[2]..=max[2]).flat_map(move |z| (min[0]..=max[0]).map(move |x| [x, y, z]))
    })
}
