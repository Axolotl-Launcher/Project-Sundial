// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn state_strings_keep_sorted_properties() {
    let state = parse_state_string("minecraft:oak_stairs[waterlogged=false,facing=north]");
    assert_eq!(state.name, "minecraft:oak_stairs");
    assert_eq!(
        state.key(),
        "minecraft:oak_stairs[facing=north,waterlogged=false]"
    );
    assert!(parse_state_string(" Minecraft:Air ").is_air());
    assert!(parse_state_string("CAVE_AIR").is_air());
    assert!(!parse_state_string("minecraft:light").is_air());
    assert!(!parse_state_string("minecraft:barrier").is_air());
    assert!(!parse_state_string("minecraft:structure_void").is_air());
}

#[test]
fn replacement_states_preserve_properties_supported_by_the_target() {
    let source = parse_state_string("minecraft:oak_slab[type=top,waterlogged=true,custom=source]");
    let target = parse_state_string("minecraft:stone_slab[type=bottom,waterlogged=false]");

    assert_eq!(
        replacement_state(&source, &target, false).key(),
        "minecraft:stone_slab[type=top,waterlogged=true]"
    );
}

#[test]
fn state_edits_override_only_the_properties_the_target_carries() {
    let source = parse_state_string(
        "minecraft:oak_stairs[facing=north,half=top,shape=straight,waterlogged=false]",
    );
    let target = parse_state_string("minecraft:oak_stairs[facing=west]");

    assert_eq!(
        replacement_state(&source, &target, true).key(),
        "minecraft:oak_stairs[facing=west,half=top,shape=straight,waterlogged=false]"
    );
}

#[test]
fn varints_decode_palette_values() {
    let bytes = [0xac, 0x02];
    let mut slice = bytes.as_slice();
    assert_eq!(read_varint(&mut slice).unwrap(), 300);
    assert!(slice.is_empty());
}

#[test]
fn litematic_values_can_cross_long_boundaries() {
    let packed = [0u64, 0b10101u64];
    let packed = packed.map(|value| value as i64);
    assert_eq!(unpack_litematic_value(&packed, 12, 5), 16);
}

#[test]
fn litematic_block_positions_start_at_the_region_minimum() {
    assert_eq!(
        litematic_block_position([6, 20, -4], [2, 1, 1]),
        [8, 21, -3]
    );
}

#[test]
fn region_chunks_handle_negative_coordinates() {
    let builder = SessionBuilder::new();
    let mut region = builder
        .new_region(
            "region-0".to_string(),
            "Negative".to_string(),
            [-1, -1, -1],
            [1, 1, 1],
            [-1, -1, -1],
        )
        .unwrap();
    region
        .set_block([-1, -1, -1], 1, &mut { MAX_CHUNKS })
        .unwrap();
    assert_eq!(region.chunks[&[-1, -1, -1]].blocks[4095], 1);
}

#[test]
fn cloned_schematic_regions_copy_only_edited_chunk_data() {
    let builder = SessionBuilder::new();
    let mut original = builder
        .new_region(
            "region".to_string(),
            "Region".to_string(),
            [0, 0, 0],
            [32, 1, 1],
            [0, 0, 0],
        )
        .unwrap();
    original
        .set_block([0, 0, 0], 1, &mut { MAX_CHUNKS })
        .unwrap();
    original
        .set_block([16, 0, 0], 1, &mut { MAX_CHUNKS })
        .unwrap();
    let mut edited = original.clone();
    for position in [[0, 0, 0], [1, 0, 0]] {
        assert!(Arc::ptr_eq(
            &original.chunks[&position].blocks,
            &edited.chunks[&position].blocks
        ));
    }
    edited.set_block([0, 0, 0], 2, &mut { MAX_CHUNKS }).unwrap();
    assert_eq!(original.block_at([0, 0, 0]), 1);
    assert_eq!(edited.block_at([0, 0, 0]), 2);
    assert!(!Arc::ptr_eq(
        &original.chunks[&[0, 0, 0]].blocks,
        &edited.chunks[&[0, 0, 0]].blocks
    ));
    assert!(Arc::ptr_eq(
        &original.chunks[&[1, 0, 0]].blocks,
        &edited.chunks[&[1, 0, 0]].blocks
    ));
    edited
        .set_block([16, 0, 0], 0, &mut { MAX_CHUNKS })
        .unwrap();
    assert_eq!(original.block_at([16, 0, 0]), 1);
    assert_eq!(edited.block_at([16, 0, 0]), 0);
}

#[test]
fn alternate_air_states_collapse_to_the_global_air_palette_entry() {
    let mut litematic_palette = NbtList::new();
    litematic_palette.push_tag(palette_entry("minecraft:cave_air"));
    litematic_palette.push_tag(palette_entry("minecraft:stone"));
    let mut litematic_region = NbtCompound::new();
    litematic_region.put("Position", vec3(0, 0, 0));
    litematic_region.put("Size", vec3(2, 1, 1));
    litematic_region.put("BlockStatePalette", litematic_palette);
    litematic_region.put("BlockStates", long_array(vec![4]));
    let mut litematic_regions = NbtCompound::new();
    litematic_regions.put("Region", litematic_region);
    let mut litematic_root = NbtCompound::new();
    litematic_root.put("Version", 6i32);
    litematic_root.put("MinecraftDataVersion", 3700i32);
    litematic_root.put("Regions", litematic_regions);
    let litematic = parse_litematic(
        litematic_root,
        "air.litematic".to_string(),
        "air.litematic".to_string(),
        None,
    )
    .unwrap();

    let mut sponge_palette = NbtCompound::new();
    sponge_palette.put("minecraft:void_air", 0i32);
    sponge_palette.put("minecraft:stone", 1i32);
    let mut sponge_blocks = NbtCompound::new();
    sponge_blocks.put("Palette", sponge_palette);
    sponge_blocks.put("BlockData", byte_array(vec![0, 1]));
    let mut sponge_schematic = NbtCompound::new();
    sponge_schematic.put("Version", 3i32);
    sponge_schematic.put("DataVersion", 3700i32);
    sponge_schematic.put("Width", 2i16);
    sponge_schematic.put("Height", 1i16);
    sponge_schematic.put("Length", 1i16);
    sponge_schematic.put("Blocks", sponge_blocks);
    let mut sponge_root = NbtCompound::new();
    sponge_root.put("Schematic", sponge_schematic);
    let sponge = parse_sponge(
        sponge_root,
        "air.schem".to_string(),
        "air.schem".to_string(),
        None,
    )
    .unwrap();

    for session in [&litematic, &sponge] {
        assert_eq!(session.manifest.block_count, 1);
        assert_eq!(session.manifest.palette.len(), 2);
        assert_eq!(session.manifest.palette[0].name, "minecraft:air");
        assert_eq!(session.manifest.palette[1].name, "minecraft:stone");
    }
}

#[test]
fn litematic_fixture_normalizes_negative_axes_from_the_minimum_corner() {
    let mut palette = NbtList::new();
    palette.push_tag(palette_entry("minecraft:air"));
    palette.push_tag(palette_entry("minecraft:stone"));
    palette.push_tag(palette_entry("minecraft:dirt"));

    let mut negative = NbtCompound::new();
    negative.put("Position", vec3(10, 5, 3));
    negative.put("Size", vec3(-3, -2, -2));
    negative.put("BlockStatePalette", palette.clone());
    negative.put(
        "BlockStates",
        long_array(pack_litematic_values(
            &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2],
            2,
        )),
    );

    let mut positive = NbtCompound::new();
    positive.put("Position", vec3(-2, 4, 2));
    positive.put("Size", vec3(1, 1, 1));
    positive.put("BlockStatePalette", palette);
    positive.put("BlockStates", long_array(vec![1]));

    let mut regions = NbtCompound::new();
    regions.put("Negative", negative);
    regions.put("Positive", positive);
    let mut root = NbtCompound::new();
    root.put("Version", 6i32);
    root.put("MinecraftDataVersion", 3700i32);
    root.put("Regions", regions);

    let session = parse_litematic(
        root,
        "fixture.litematic".to_string(),
        "fixture.litematic".to_string(),
        None,
    )
    .unwrap();
    let negative_index = session
        .regions
        .iter()
        .position(|region| region.manifest.name == "Negative")
        .unwrap();
    assert_eq!(
        palette_at(&session, negative_index, [8, 4, 2]).name,
        "minecraft:stone"
    );
    assert_eq!(
        palette_at(&session, negative_index, [10, 5, 3]).name,
        "minecraft:dirt"
    );
    assert_eq!(session.manifest.regions.len(), 2);
}

#[test]
fn sponge_v2_and_v3_fixtures_parse_offsets_and_varints() {
    for version in [2, 3] {
        let session = parse_sponge(
            sponge_fixture(version),
            "fixture.schem".to_string(),
            "fixture.schem".to_string(),
            None,
        )
        .unwrap();
        assert_eq!(session.manifest.format, format!("schem_v{version}"));
        assert_eq!(session.manifest.min, [-4, 8, 2]);
        assert_eq!(session.manifest.block_count, 1);
        assert_eq!(palette_at(&session, 0, [-4, 8, 2]).name, "minecraft:stone");
    }
}

#[test]
fn edits_refresh_materials_and_export_to_supported_formats() {
    let mut session = parse_sponge(
        sponge_fixture(3),
        "fixture.schem".to_string(),
        "fixture.schem".to_string(),
        None,
    )
    .unwrap();
    session.regions[0]
        .set_block([-4, 8, 2], 0, &mut { MAX_CHUNKS })
        .unwrap();
    session.regions[0]
        .set_block([-3, 8, 2], 1, &mut { MAX_CHUNKS })
        .unwrap();
    session.refresh_manifest();
    assert_eq!(session.manifest.block_count, 1);
    assert_eq!(session.manifest.materials[0].name, "minecraft:stone");

    let bytes = export_sponge_v3(&session).unwrap();
    let root = read_root(&bytes).unwrap();
    let exported = parse_sponge(
        root,
        "exported.schem".to_string(),
        "exported.schem".to_string(),
        None,
    )
    .unwrap();
    assert_eq!(exported.manifest.format, "schem_v3");
    assert_eq!(palette_at(&exported, 0, [-3, 8, 2]).name, "minecraft:stone");

    let bytes = export_litematic(&session, "Test").unwrap();
    let root = read_root(&bytes).unwrap();
    let exported = parse_litematic(
        root,
        "exported.litematic".to_string(),
        "exported.litematic".to_string(),
        None,
    )
    .unwrap();
    assert_eq!(exported.manifest.format, "litematic");
    assert_eq!(exported.manifest.size, [2, 1, 1]);
    assert_eq!(palette_at(&exported, 0, [-3, 8, 2]).name, "minecraft:stone");
}

#[test]
fn current_and_snapshot_schematics_keep_their_original_data_version_on_export() {
    for data_version in [3700, 5005, 5023] {
        check_version(data_version);
    }
}
fn check_version(data_version: i32) {
    let mut fixture = sponge_fixture(3);
    let schematic = fixture.compound_mut("Schematic").unwrap();
    schematic.put("DataVersion", data_version);
    let palette = schematic
        .compound_mut("Blocks")
        .unwrap()
        .compound_mut("Palette")
        .unwrap();
    palette.remove("minecraft:stone");
    palette.put("minecraft:cinnabar", 1i32);
    let mut session =
        parse_sponge(fixture, "test.schem".into(), "test.schem".into(), None).unwrap();
    session.regions[0]
        .set_block([-3, 8, 2], 1, &mut { MAX_CHUNKS })
        .unwrap();
    session.refresh_manifest();
    for (bytes, litematic) in [
        (export_sponge_v3(&session).unwrap(), false),
        (export_litematic(&session, "Test").unwrap(), true),
    ] {
        let root = read_root(&bytes).unwrap();
        let exported = if litematic {
            parse_litematic(root, "test.litematic".into(), "test.litematic".into(), None)
        } else {
            parse_sponge(root, "test.schem".into(), "test.schem".into(), None)
        }
        .unwrap();
        assert_eq!(exported.manifest.data_version, Some(data_version));
        assert_eq!(
            palette_at(&exported, 0, [-3, 8, 2]).name,
            "minecraft:cinnabar"
        );
    }
}
