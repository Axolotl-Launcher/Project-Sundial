// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn sponge_container_and_entity_data_survive_litematic_export() {
    for version in [2, 3] {
        let session = parse_sponge(
            sponge_container_fixture(version),
            "fixture.schem".into(),
            "fixture.schem".into(),
            None,
        )
        .unwrap();
        let exported = read_root(&export_litematic(&session, "Test").unwrap()).unwrap();
        // Sponge sources still produce a plain version 6 skeleton root.
        assert_eq!(exported.int("Version").unwrap(), 6);
        assert_eq!(exported.int("SubVersion").unwrap(), 1);
        let region = exported
            .compound("Regions")
            .unwrap()
            .compound("Main")
            .unwrap();
        assert_eq!(
            compound_vec3(region.compound("Position").unwrap()).unwrap(),
            [-4, 8, 2],
            "v{version}"
        );
        let tiles = region.list("TileEntities").unwrap();
        assert_eq!(tiles.len(), 1, "v{version}");
        let chest = list_compound(tiles, 0);
        assert_eq!(compound_vec3(chest).unwrap(), [0, 0, 0], "v{version}");
        assert_eq!(chest.text("id").unwrap(), "minecraft:chest", "v{version}");
        assert_diamond_stack(chest.list("Items").unwrap());
        let entities = region.list("Entities").unwrap();
        assert_eq!(entities.len(), 1, "v{version}");
        let entity = list_compound(entities, 0);
        assert_eq!(
            entity.text("id").unwrap(),
            "minecraft:hopper_minecart",
            "v{version}"
        );
        assert_eq!(entity.text("CustomName").unwrap(), "Cart", "v{version}");
        assert_eq!(
            list_doubles(entity.list("Pos").unwrap()),
            vec![0.5, 0.0, 0.5],
            "v{version}"
        );
        for key in ["PendingBlockTicks", "PendingFluidTicks"] {
            assert_eq!(region.list(key).unwrap().len(), 0, "{key} v{version}");
        }
    }
}

#[test]
fn sponge_roundtrip_preserves_container_and_entity_data() {
    let session = parse_sponge(
        sponge_container_fixture(3),
        "fixture.schem".into(),
        "fixture.schem".into(),
        None,
    )
    .unwrap();
    let root = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    let schematic = root.compound("Schematic").unwrap();
    let blocks = schematic.compound("Blocks").unwrap();
    let tiles = blocks.list("BlockEntities").unwrap();
    assert_eq!(tiles.len(), 1);
    let chest = list_compound(tiles, 0);
    assert_eq!(chest.ints("Pos").unwrap(), &[0, 0, 0][..]);
    assert_eq!(chest.text("Id").unwrap(), "minecraft:chest");
    // Version 3 keeps the payload nested under `Data`.
    assert_diamond_stack(chest.compound("Data").unwrap().list("Items").unwrap());
    let entities = schematic.list("Entities").unwrap();
    assert_eq!(entities.len(), 1);
    let entity = list_compound(entities, 0);
    assert_eq!(entity.text("Id").unwrap(), "minecraft:hopper_minecart");
    assert_eq!(
        entity.compound("Data").unwrap().text("CustomName").unwrap(),
        "Cart"
    );
}

#[test]
fn sponge_root_siblings_survive_export() {
    let mut fixture = sponge_container_fixture(3);
    fixture.put("ExtensionData", "keep me");
    let session = parse_sponge(
        fixture,
        "fixture.schem".into(),
        "fixture.schem".into(),
        None,
    )
    .unwrap();
    let root = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    assert_eq!(root.text("ExtensionData").unwrap(), "keep me");

    // A version 2 source is rewritten from an empty root, so its top level
    // fields must not leak into the version 3 output.
    let session = parse_sponge(
        sponge_container_fixture(2),
        "fixture.schem".into(),
        "fixture.schem".into(),
        None,
    )
    .unwrap();
    let root = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    assert!(root.short("Width").is_err());
    assert_eq!(
        root.compound("Schematic").unwrap().int("Version").unwrap(),
        3
    );
}

#[test]
fn oversized_preserved_data_is_rejected() {
    let session = container_session();
    let preserved = session.preserved.as_ref().unwrap();
    let size = preserved_size(preserved);
    assert!(size > 0);
    assert!(check_preserved_budget(preserved, 8).is_err());
    assert!(check_preserved_budget(preserved, size).is_ok());
    // The size estimate counts what the exporter would write back.
    let root = match preserved {
        PreservedSchematic::Litematic(root) => root.as_ref(),
        PreservedSchematic::Sponge(_) => panic!("expected a litematic"),
    };
    assert!(compound_size(root) >= 8);
}

#[test]
fn conversion_keeps_source_metadata() {
    // Litematic metadata the manifest does not model reaches Sponge.
    let session = container_session();
    let root = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    let metadata = root
        .compound("Schematic")
        .unwrap()
        .compound("Metadata")
        .unwrap();
    assert_eq!(metadata.ints("PreviewImageData").unwrap(), &[1, 2, 3][..]);

    // Sponge metadata the manifest does not model reaches Litematic.
    let mut fixture = sponge_container_fixture(3);
    let mut sponge_metadata = NbtCompound::new();
    sponge_metadata.put("Date", 1234i64);
    sponge_metadata.put("CustomField", "keep me");
    fixture
        .compound_mut("Schematic")
        .unwrap()
        .put("Metadata", sponge_metadata);
    let session = parse_sponge(
        fixture,
        "fixture.schem".into(),
        "fixture.schem".into(),
        None,
    )
    .unwrap();
    let root = read_root(&export_litematic(&session, "Test").unwrap()).unwrap();
    let metadata = root.compound("Metadata").unwrap();
    assert_eq!(metadata.long("Date").unwrap(), 1234);
    assert_eq!(metadata.text("CustomField").unwrap(), "keep me");
}

#[test]
fn litematic_container_data_converts_to_sponge_entries() {
    let session = container_session();
    let root = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    let schematic = root.compound("Schematic").unwrap();
    assert_eq!(schematic.ints("Offset").unwrap(), &[8, 2, -4][..]);
    let blocks = schematic.compound("Blocks").unwrap();
    let tiles = blocks.list("BlockEntities").unwrap();
    assert_eq!(tiles.len(), 1);
    let chest = list_compound(tiles, 0);
    // Sponge positions are relative to the schematic origin, so the
    // region-local chest at 0,0,0 stays at 0,0,0.
    assert_eq!(chest.ints("Pos").unwrap(), &[0, 0, 0][..]);
    assert_eq!(chest.text("Id").unwrap(), "minecraft:chest");
    assert_diamond_stack(chest.compound("Data").unwrap().list("Items").unwrap());
    let entities = schematic.list("Entities").unwrap();
    assert_eq!(entities.len(), 1);
    let entity = list_compound(entities, 0);
    assert_eq!(entity.text("Id").unwrap(), "minecraft:hopper_minecart");
    assert_eq!(
        list_doubles(entity.list("Pos").unwrap()),
        vec![0.5, 0.0, 0.5]
    );
}

#[test]
fn transforms_move_sponge_container_and_entity_data() {
    for transform in [
        PreviewTransform::RotateClockwise,
        PreviewTransform::RotateCounterClockwise,
        PreviewTransform::MirrorX,
        PreviewTransform::MirrorZ,
    ] {
        let mut session = parse_sponge(
            sponge_container_fixture(3),
            "fixture.schem".into(),
            "fixture.schem".into(),
            None,
        )
        .unwrap();
        session.apply_transform(transform).unwrap();
        let exported = read_root(&export_litematic(&session, "Test").unwrap()).unwrap();
        let reimported = parse_litematic(
            exported.clone(),
            "exported.litematic".into(),
            "exported.litematic".into(),
            None,
        )
        .unwrap();
        let region = exported
            .compound("Regions")
            .unwrap()
            .compound("Main")
            .unwrap();
        let min = compound_vec3(region.compound("Position").unwrap()).unwrap();
        let chest = list_compound(region.list("TileEntities").unwrap(), 0);
        let local = compound_vec3(chest).unwrap();
        let world = [min[0] + local[0], min[1] + local[1], min[2] + local[2]];
        // The chest block and its container data must stay on one cell.
        assert_eq!(
            palette_at(&reimported, 0, world).name,
            "minecraft:chest",
            "{transform:?}"
        );
        let entity = list_compound(region.list("Entities").unwrap(), 0);
        let Some(PreservedPosition::Point(point)) = preserved_entry_position(entity) else {
            panic!("entity has no position");
        };
        assert_eq!(
            [
                point[0].floor() as i32,
                point[1].floor() as i32,
                point[2].floor() as i32
            ],
            local,
            "{transform:?}"
        );
    }
}

#[test]
fn transforms_rotate_preserved_entity_orientation() {
    // The fixture entity faces yaw 90 (west).
    for (transform, expected) in [
        (PreviewTransform::RotateClockwise, 0.0f32),
        (PreviewTransform::RotateCounterClockwise, 180.0),
        (PreviewTransform::MirrorX, 270.0),
        (PreviewTransform::MirrorZ, 90.0),
    ] {
        let mut session = parse_sponge(
            sponge_container_fixture(3),
            "fixture.schem".into(),
            "fixture.schem".into(),
            None,
        )
        .unwrap();
        session.apply_transform(transform).unwrap();
        let exported = read_root(&export_litematic(&session, "Test").unwrap()).unwrap();
        let region = exported
            .compound("Regions")
            .unwrap()
            .compound("Main")
            .unwrap();
        let entity = list_compound(region.list("Entities").unwrap(), 0);
        let yaw = match entity.list("Rotation").unwrap().first() {
            Some(NbtTag::Float(value)) => *value,
            _ => panic!("entity has no yaw"),
        };
        assert_eq!(yaw, expected, "{transform:?}");
    }
}

#[test]
fn transforms_permute_sponge_biomes_with_the_blocks() {
    for (transform, expected) in [
        (PreviewTransform::RotateClockwise, vec![1, 0, 0, 2]),
        (PreviewTransform::RotateCounterClockwise, vec![2, 0, 0, 1]),
        (PreviewTransform::MirrorX, vec![1, 0, 0, 2]),
        (PreviewTransform::MirrorZ, vec![2, 0, 0, 1]),
    ] {
        let mut session = parse_sponge(
            sponge_biome_fixture(),
            "fixture.schem".into(),
            "fixture.schem".into(),
            None,
        )
        .unwrap();
        session.apply_transform(transform).unwrap();
        let exported = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
        let schematic = exported.compound("Schematic").unwrap();
        let biomes = schematic.compound("Biomes").unwrap();
        let indices = biome_indices(biomes);
        assert_eq!(indices, expected, "{transform:?}");
        // The chest starts in cell 0 with biome 0; both have to end up in
        // the same cell, or the biomes were permuted independently of the
        // blocks.
        let blocks = schematic.compound("Blocks").unwrap();
        let block_indices = varint_indices(blocks, "Data");
        let chest = block_indices.iter().position(|index| *index == 1).unwrap();
        assert_eq!(indices[chest], 0, "{transform:?}");
    }
}

#[test]
fn transforms_drop_biomes_that_do_not_match_the_region() {
    let mut root = sponge_biome_fixture();
    let schematic = root.compound_mut("Schematic").unwrap();
    let biomes = schematic.compound_mut("Biomes").unwrap();
    biomes.put("Data", byte_array(vec![0, 1, 2]));
    let mut session =
        parse_sponge(root, "fixture.schem".into(), "fixture.schem".into(), None).unwrap();
    session
        .apply_transform(PreviewTransform::RotateClockwise)
        .unwrap();
    let exported = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    let schematic = exported.compound("Schematic").unwrap();
    // A stale array cannot be permuted, so it must not be re-emitted.
    assert!(schematic.compound("Biomes").is_err());
}
