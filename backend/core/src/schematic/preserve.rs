// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[derive(Clone, Copy)]
pub(super) enum PreservedPosition {
    /// Litematic block entities and scheduled ticks use flat `x`/`y`/`z` tags.
    FlatBlock([i32; 3]),
    /// Sponge block entities and scheduled ticks use a `Pos` int array.
    ArrayBlock([i32; 3]),
    /// Entities use a `Pos` list of doubles in both formats.
    Point([f64; 3]),
}

pub(super) fn preserved_entry_position(compound: &NbtCompound) -> Option<PreservedPosition> {
    if let (Ok(x), Ok(y), Ok(z)) = (compound.int("x"), compound.int("y"), compound.int("z")) {
        return Some(PreservedPosition::FlatBlock([x, y, z]));
    }
    if let Ok(values) = compound.ints("Pos")
        && values.len() >= 3
    {
        return Some(PreservedPosition::ArrayBlock([
            values[0], values[1], values[2],
        ]));
    }
    let list = compound.list("Pos").ok()?;
    if list.len() < 3 {
        return None;
    }
    let mut values = [0.0f64; 3];
    for (index, tag) in list.iter().enumerate().take(3) {
        match tag {
            NbtTag::Double(value) => values[index] = *value,
            NbtTag::Float(value) => values[index] = f64::from(*value),
            _ => return None,
        }
    }
    Some(PreservedPosition::Point(values))
}

pub(super) fn write_preserved_entry_position(
    compound: &mut NbtCompound,
    position: PreservedPosition,
) {
    match position {
        PreservedPosition::FlatBlock(values) => {
            compound.put("x", values[0]);
            compound.put("y", values[1]);
            compound.put("z", values[2]);
        }
        PreservedPosition::ArrayBlock(values) => {
            compound.put("Pos", int_array(values.to_vec()));
        }
        PreservedPosition::Point(values) => {
            let mut list = NbtList::new();
            for value in values {
                list.push_tag(value);
            }
            compound.put("Pos", list);
        }
    }
}

pub(super) fn transform_preserved_position(
    position: PreservedPosition,
    size: [u32; 3],
    transform: PreviewTransform,
) -> PreservedPosition {
    match position {
        PreservedPosition::FlatBlock(values) => {
            PreservedPosition::FlatBlock(transform_local_position(values, size, transform))
        }
        PreservedPosition::ArrayBlock(values) => {
            PreservedPosition::ArrayBlock(transform_local_position(values, size, transform))
        }
        PreservedPosition::Point(values) => {
            PreservedPosition::Point(transform_local_point(values, size, transform))
        }
    }
}

pub(super) fn transform_entry_list(
    list: &mut NbtList,
    size: [u32; 3],
    transform: PreviewTransform,
) {
    for entry in list.iter_mut() {
        let NbtTag::Compound(compound) = entry else {
            continue;
        };
        transform_entry_orientation(compound, transform);
        let Some(position) = preserved_entry_position(compound) else {
            continue;
        };
        write_preserved_entry_position(
            compound,
            transform_preserved_position(position, size, transform),
        );
    }
}

/// Keeps an entity looking the way the transform turned the world: yaw is the
/// only orientation field both formats agree on, and it lives at the top level
/// in Litematic but under `Data` in Sponge.
pub(super) fn transform_entry_orientation(compound: &mut NbtCompound, transform: PreviewTransform) {
    transform_yaw(compound, transform);
    if let Ok(data) = compound.compound_mut("Data") {
        transform_yaw(data, transform);
    }
}

pub(super) fn transform_yaw(compound: &mut NbtCompound, transform: PreviewTransform) {
    let Ok(rotation) = compound.list_mut("Rotation") else {
        return;
    };
    let yaw = match rotation.first() {
        Some(NbtTag::Float(value)) => *value,
        _ => return,
    };
    // Yaw 0 faces south and increases towards west, so the clockwise mapping
    // (x, z) -> (z, -x) turns it by -90 degrees.
    let rotated = match transform {
        PreviewTransform::RotateClockwise => yaw - 90.0,
        PreviewTransform::RotateCounterClockwise => yaw + 90.0,
        PreviewTransform::MirrorX => -yaw,
        PreviewTransform::MirrorZ => 180.0 - yaw,
    };
    if let Some(slot) = rotation.first_mut() {
        *slot = NbtTag::Float(rotated.rem_euclid(360.0));
    }
}

/// Biome indices use the same `x + z * width + y * width * length` space as
/// the block array, so a transform permutes them exactly like the blocks.
/// A container whose entry count does not match the region is dropped instead
/// of re-emitted: a stale array would assign every biome to the wrong cell,
/// while dropping it only leaves the target's own biomes in place.
pub(super) fn transform_sponge_biomes(
    root: &mut NbtCompound,
    size: [u32; 3],
    transform: PreviewTransform,
) {
    let Ok(schematic) = root.compound_mut("Schematic") else {
        return;
    };
    // The borrow has to end before `insert`, hence the separate binding.
    let biomes = schematic.remove("Biomes");
    match biomes {
        Some(NbtTag::Compound(biomes)) => {
            if let Some(biomes) = transform_biome_container(biomes, size, transform) {
                schematic.put("Biomes", biomes);
            }
        }
        Some(other) => schematic.put("Biomes", other),
        None => {}
    }
}

pub(super) fn transform_biome_container(
    mut biomes: NbtCompound,
    size: [u32; 3],
    transform: PreviewTransform,
) -> Option<NbtCompound> {
    let data = match biomes.remove("Data")? {
        NbtTag::ByteArray(values) => values,
        _ => return None,
    };
    let total = usize::try_from(volume(size)).ok()?;
    let bytes = data.iter().map(|value| *value as u8).collect::<Vec<_>>();
    let mut reader = bytes.as_slice();
    let mut entries = Vec::with_capacity(total);
    while !reader.is_empty() {
        entries.push(read_varint(&mut reader).ok()?);
    }
    if entries.len() != total {
        return None;
    }
    let transformed_size = match transform {
        PreviewTransform::RotateClockwise | PreviewTransform::RotateCounterClockwise => {
            [size[2], size[1], size[0]]
        }
        PreviewTransform::MirrorX | PreviewTransform::MirrorZ => size,
    };
    let width = size[0] as usize;
    let depth = size[2] as usize;
    let transformed_width = transformed_size[0] as usize;
    let transformed_depth = transformed_size[2] as usize;
    let mut output = vec![0u32; total];
    for (index, entry) in entries.into_iter().enumerate() {
        let cell = [
            (index % width) as i32,
            (index / (width * depth)) as i32,
            ((index / width) % depth) as i32,
        ];
        let moved = transform_local_position(cell, size, transform);
        let target = moved[0] as usize
            + moved[2] as usize * transformed_width
            + moved[1] as usize * transformed_width * transformed_depth;
        *output.get_mut(target)? = entry;
    }
    let mut encoded = Vec::with_capacity(total);
    for value in output {
        write_varint(value, &mut encoded);
    }
    biomes.put("Data", byte_array(encoded));
    Some(biomes)
}

pub(super) fn transform_preserved_region(
    region: &mut NbtCompound,
    size: [u32; 3],
    transform: PreviewTransform,
) {
    for key in PRESERVED_POSITION_LISTS {
        if let Ok(list) = region.list_mut(key) {
            transform_entry_list(list, size, transform);
        }
    }
}
