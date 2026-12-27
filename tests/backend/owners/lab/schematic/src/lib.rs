// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn input_limits_apply_to_bytes_read_even_without_file_metadata() {
    assert_eq!(read_input(&b"abc"[..], 3).unwrap(), b"abc");
    let mut stream = &b"abcde"[..];
    assert!(read_input(&mut stream, 3).is_err());
    assert_eq!(stream, b"e");
}

#[test]
fn cancelled_decodes_do_not_consume_the_reader() {
    let mut stream = &b"abc"[..];
    let result = decode(&mut stream, Path::new("missing"), &AtomicBool::new(true));
    assert_eq!(
        result.err().as_deref(),
        Some("Schematic preview request was cancelled")
    );
    assert_eq!(stream, b"abc");
}

fn vec3(x: i32, y: i32, z: i32) -> NbtCompound {
    let mut value = NbtCompound::new();
    value.put("x", x);
    value.put("y", y);
    value.put("z", z);
    value
}

fn palette_entry(name: &str) -> NbtCompound {
    let mut value = NbtCompound::new();
    value.put("Name", name);
    value
}

fn palette_at(
    session: &PreviewSession,
    region_index: usize,
    position: [i32; 3],
) -> &PreviewBlockState {
    let chunk_position = position.map(|value| value.div_euclid(16));
    let local = position.map(|value| value.rem_euclid(16) as usize);
    let block_index = local[1] * 256 + local[2] * 16 + local[0];
    let palette_index =
        session.regions[region_index].chunks[&chunk_position].blocks[block_index] as usize;
    &session.manifest.palette[palette_index]
}

fn sponge_fixture(version: i32) -> NbtCompound {
    let mut palette = NbtCompound::new();
    palette.put("minecraft:air", 0i32);
    palette.put("minecraft:stone", 1i32);
    let mut blocks = NbtCompound::new();
    blocks.put("Palette", palette);
    blocks.put("BlockData", byte_array(vec![1, 0]));
    let mut schematic = NbtCompound::new();
    schematic.put("Version", version);
    schematic.put("DataVersion", 3700i32);
    schematic.put("Width", 2i16);
    schematic.put("Height", 1i16);
    schematic.put("Length", 1i16);
    schematic.put("Offset", int_array(vec![-4, 8, 2]));
    if version == 3 {
        schematic.put("Blocks", blocks);
    } else {
        for (key, value) in blocks {
            schematic.put(key, value);
        }
    }
    let mut root = NbtCompound::new();
    if version == 3 {
        root.put("Schematic", schematic);
    } else {
        root = schematic;
    }
    root
}

/// 2x1x1 Sponge schematic holding one chest at the origin, one minecart
/// entity on top of it, and a non-default `Offset`.
fn sponge_container_fixture(version: i32) -> NbtCompound {
    let mut palette = NbtCompound::new();
    palette.put("minecraft:air", 0i32);
    palette.put("minecraft:chest", 1i32);
    let items = diamond_items();
    let mut block_entity = NbtCompound::new();
    block_entity.put("Pos", int_array(vec![0, 0, 0]));
    block_entity.put("Id", "minecraft:chest");
    let mut entity = NbtCompound::new();
    let mut entity_position = NbtList::new();
    for value in [0.5f64, 0.0, 0.5] {
        entity_position.push_tag(value);
    }
    entity.put("Pos", entity_position);
    entity.put("Id", "minecraft:hopper_minecart");
    let mut rotation = NbtList::new();
    for value in [90.0f32, 0.0] {
        rotation.push_tag(value);
    }
    // Version 3 nests the payload under `Data`; version 2 keeps it flat
    // next to `Pos` and `Id`, so the fixture exercises both shapes.
    if version == 3 {
        let mut block_data = NbtCompound::new();
        block_data.put("Items", items);
        block_entity.put("Data", block_data);
        let mut entity_data = NbtCompound::new();
        entity_data.put("CustomName", "Cart");
        entity_data.put("Rotation", rotation);
        entity.put("Data", entity_data);
    } else {
        block_entity.put("Items", items);
        entity.put("CustomName", "Cart");
        entity.put("Rotation", rotation);
    }
    let mut block_entities = NbtList::new();
    block_entities.push_tag(block_entity);
    let mut entities = NbtList::new();
    entities.push_tag(entity);

    let mut blocks = NbtCompound::new();
    blocks.put("Palette", palette);
    blocks.put("BlockData", byte_array(vec![1, 0]));
    blocks.put("BlockEntities", block_entities);
    let mut schematic = NbtCompound::new();
    schematic.put("Version", version);
    schematic.put("DataVersion", 3700i32);
    schematic.put("Width", 2i16);
    schematic.put("Height", 1i16);
    schematic.put("Length", 1i16);
    schematic.put("Offset", int_array(vec![-4, 8, 2]));
    schematic.put("Entities", entities);
    if version == 3 {
        schematic.put("Blocks", blocks);
        let mut root = NbtCompound::new();
        root.put("Schematic", schematic);
        root
    } else {
        for (key, value) in blocks {
            schematic.put(key, value);
        }
        schematic
    }
}

fn list_compound(list: &NbtList, index: usize) -> &NbtCompound {
    match list.get(index) {
        Some(NbtTag::Compound(compound)) => compound,
        _ => panic!("entry {index} is missing or not a compound"),
    }
}

fn list_doubles(list: &NbtList) -> Vec<f64> {
    list.iter()
        .filter_map(|tag| match tag {
            NbtTag::Double(value) => Some(*value),
            _ => None,
        })
        .collect()
}

fn assert_diamond_stack(list: &NbtList) {
    assert_eq!(list.len(), 1);
    let item = list_compound(list, 0);
    assert_eq!(item.byte("Slot").unwrap(), 0);
    assert_eq!(item.text("id").unwrap(), "minecraft:diamond");
    assert_eq!(item.int("count").unwrap(), 64);
}

/// A 2x1x2 version 3 schematic with one distinct biome index per cell and a
/// chest in the first cell, so the exported arrays show whether the biomes
/// followed the blocks.
fn sponge_biome_fixture() -> NbtCompound {
    let mut palette = NbtCompound::new();
    palette.put("minecraft:air", 0i32);
    palette.put("minecraft:chest", 1i32);
    let mut blocks = NbtCompound::new();
    blocks.put("Palette", palette);
    blocks.put("BlockData", byte_array(vec![1, 0, 0, 0]));
    let mut biome_palette = NbtCompound::new();
    for (index, biome) in ["minecraft:plains", "minecraft:desert", "minecraft:ocean"]
        .into_iter()
        .enumerate()
    {
        biome_palette.put(biome, index as i32);
    }
    let mut biomes = NbtCompound::new();
    biomes.put("Palette", biome_palette);
    biomes.put("Data", byte_array(vec![0, 1, 2, 0]));
    let mut schematic = NbtCompound::new();
    schematic.put("Version", 3i32);
    schematic.put("DataVersion", 3700i32);
    schematic.put("Width", 2i16);
    schematic.put("Height", 1i16);
    schematic.put("Length", 2i16);
    schematic.put("Offset", int_array(vec![0, 0, 0]));
    schematic.put("Blocks", blocks);
    schematic.put("Biomes", biomes);
    let mut root = NbtCompound::new();
    root.put("Schematic", schematic);
    root
}

fn varint_indices(compound: &NbtCompound, key: &str) -> Vec<u32> {
    let data = compound.bytes(key).unwrap();
    let bytes = data.iter().map(|value| *value as u8).collect::<Vec<_>>();
    let mut reader = bytes.as_slice();
    let mut output = Vec::new();
    while !reader.is_empty() {
        output.push(read_varint(&mut reader).unwrap());
    }
    output
}

fn biome_indices(biomes: &NbtCompound) -> Vec<u32> {
    varint_indices(biomes, "Data")
}

/// A version 2 schematic whose entity payload carries a compound named
/// `Data`, which the version 3 wrapper also uses for the payload itself.
fn sponge_v2_fixture_with_data_payload() -> NbtCompound {
    let mut root = sponge_container_fixture(2);
    let entities = root.list_mut("Entities").unwrap();
    let Some(NbtTag::Compound(entity)) = entities.first_mut() else {
        panic!("fixture has no entity");
    };
    let mut payload = NbtCompound::new();
    payload.put("value", 1i32);
    entity.put("Data", payload);
    root
}

fn container_litematic_fixture() -> NbtCompound {
    let mut palette = NbtList::new();
    for name in ["minecraft:chest", "minecraft:stone", "minecraft:cave_air"] {
        palette.push_tag(palette_entry(name));
    }
    // "Storage" spans 3x1x2 blocks with a negative X size, so the stored
    // Position is the far corner instead of the minimum corner.
    let packed = pack_litematic_values(&[0, 1, 1, 1, 1, 2], 2);

    let mut item = NbtCompound::new();
    item.put("Slot", 0i8);
    item.put("id", "minecraft:diamond");
    item.put("count", 64i32);
    let mut items = NbtList::new();
    items.push_tag(item);
    let mut chest = vec3(0, 0, 0);
    chest.put("id", "minecraft:chest");
    chest.put("Items", items);
    let mut tile_entities = NbtList::new();
    tile_entities.push_tag(chest);

    let mut entity = NbtCompound::new();
    entity.put("id", "minecraft:hopper_minecart");
    let mut entity_position = NbtList::new();
    for value in [0.5f64, 0.0, 0.5] {
        entity_position.push_tag(value);
    }
    entity.put("Pos", entity_position);
    let mut entities = NbtList::new();
    entities.push_tag(entity);

    let mut tick = vec3(2, 0, 1);
    tick.put("Block", "minecraft:stone");
    tick.put("Time", 20i32);
    let mut ticks = NbtList::new();
    ticks.push_tag(tick);

    let mut region = NbtCompound::new();
    region.put("Position", vec3(10, 2, -4));
    region.put("Size", vec3(-3, 1, 2));
    region.put("BlockStatePalette", palette);
    region.put("BlockStates", long_array(packed));
    region.put("TileEntities", tile_entities);
    region.put("Entities", entities);
    region.put("PendingBlockTicks", ticks.clone());
    region.put("PendingFluidTicks", ticks);
    region.put("CustomRegion", "keep region data");
    let mut regions = NbtCompound::new();
    regions.put("Storage", region);

    let mut metadata = NbtCompound::new();
    metadata.put("Name", "Storage");
    metadata.put("Author", "Fixture");
    metadata.put("TimeCreated", 1i64);
    metadata.put("PreviewImageData", int_array(vec![1, 2, 3]));

    let mut root = NbtCompound::new();
    root.put("Version", 7i32);
    root.put("SubVersion", 1i32);
    root.put("MinecraftDataVersion", 5005i32);
    root.put("CustomRoot", "keep root data");
    root.put("Metadata", metadata);
    root.put("Regions", regions);
    root
}

fn container_session() -> PreviewSession {
    parse_litematic(
        container_litematic_fixture(),
        "fixture.litematic".into(),
        "fixture.litematic".into(),
        None,
    )
    .unwrap()
}

/// The parts of a sign block entity that the preview never models, using
/// both the modern `front_text`/`back_text` layout and the pre-1.20
/// `Text1`..`Text4` fields so a lossy conversion shows up either way.
#[path = "lib/fixtures.rs"]
mod fixtures;
use fixtures::*;
#[path = "lib/basic.rs"]
mod basic;
#[path = "lib/editing.rs"]
mod editing;
#[path = "lib/exports.rs"]
mod exports;
#[path = "lib/payload.rs"]
mod payload;
#[path = "lib/sponge_data.rs"]
mod sponge_data;

fn diamond_items() -> NbtList {
    let mut item = NbtCompound::new();
    item.put("Slot", 0i8);
    item.put("id", "minecraft:diamond");
    item.put("count", 64i32);
    let mut items = NbtList::new();
    items.push_tag(item);

    items
}
