// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
fn assert_preserved_litematic(root: &NbtCompound) {
    let original = container_litematic_fixture();
    for key in [
        "Version",
        "SubVersion",
        "MinecraftDataVersion",
        "CustomRoot",
    ] {
        assert_eq!(root.get(key), original.get(key), "{key}");
    }
    assert_eq!(
        root.compound("Metadata")
            .unwrap()
            .ints("PreviewImageData")
            .unwrap(),
        &[1, 2, 3][..]
    );
    let original_region = original
        .compound("Regions")
        .unwrap()
        .compound("Storage")
        .unwrap();
    let region = root
        .compound("Regions")
        .unwrap()
        .compound("Storage")
        .unwrap();
    // Geometry is normalised to the minimum corner, matching the block
    // array that the export rebuilds from the session.
    assert_eq!(
        compound_vec3(region.compound("Position").unwrap()).unwrap(),
        [8, 2, -4]
    );
    assert_eq!(
        compound_vec3(region.compound("Size").unwrap()).unwrap(),
        [3, 1, 2]
    );
    for key in [
        "Entities",
        "TileEntities",
        "PendingBlockTicks",
        "PendingFluidTicks",
        "CustomRegion",
    ] {
        assert_eq!(region.get(key), original_region.get(key), "{key}");
    }
}

#[test]
fn litematic_roundtrip_preserves_container_entity_and_tick_data() {
    let session = container_session();
    let exported = read_root(&export_litematic(&session, "Test").unwrap()).unwrap();
    assert_preserved_litematic(&exported);
    let reimported = parse_litematic(
        exported,
        "exported.litematic".into(),
        "exported.litematic".into(),
        None,
    )
    .unwrap();
    assert_eq!(reimported.manifest.entity_count, 1);
    assert_eq!(reimported.manifest.block_entity_count, 1);
    assert_eq!(
        palette_at(&reimported, 0, [8, 2, -4]).name,
        "minecraft:chest"
    );
}

#[test]
fn editing_an_ordinary_block_keeps_container_entity_and_tick_data() {
    let mut session = container_session();
    let region_id = session.regions[0].manifest.id.clone();
    session
        .apply_session_edits(
            vec![PreviewBlockEdit {
                region_id,
                position: [10, 2, -4],
                palette_index: 0,
            }],
            Some(PreviewBlockState {
                name: "andesite".into(),
                properties: BTreeMap::new(),
            }),
            EditMode::Replace {
                overrides: BTreeMap::new(),
            },
        )
        .unwrap();
    let exported = read_root(&export_litematic(&session, "Test").unwrap()).unwrap();
    assert_preserved_litematic(&exported);
    let reimported = parse_litematic(
        exported,
        "exported.litematic".into(),
        "exported.litematic".into(),
        None,
    )
    .unwrap();
    assert_eq!(
        palette_at(&reimported, 0, [10, 2, -4]).name,
        "minecraft:andesite"
    );
    assert_eq!(
        palette_at(&reimported, 0, [9, 2, -4]).name,
        "minecraft:stone"
    );
    assert_eq!(reimported.manifest.entity_count, 1);
    assert_eq!(reimported.manifest.block_entity_count, 1);
}

#[test]
fn transforms_complement_entity_offsets_on_reversed_axes() {
    // Inside cell 0,0,0 of a 2x1x1 region, a quarter of the way along X
    // and Z.
    let point = [0.25, 0.0, 0.25];
    let size = [2, 1, 1];
    for (transform, expected) in [
        // X is reversed, so the cell moves to 1 and the offset flips.
        (PreviewTransform::MirrorX, [1.75, 0.0, 0.25]),
        // Z is reversed, so the cell stays and the Z offset flips.
        (PreviewTransform::MirrorZ, [0.25, 0.0, 0.75]),
        // Clockwise sends X to Z, so the X offset flips into Z.
        (PreviewTransform::RotateClockwise, [0.25, 0.0, 1.75]),
        // Counter clockwise sends Z to X, so the Z offset flips into X.
        (PreviewTransform::RotateCounterClockwise, [0.75, 0.0, 0.25]),
    ] {
        assert_eq!(
            transform_local_point(point, size, transform),
            expected,
            "{transform:?}"
        );
    }
}

#[test]
fn transforms_move_preserved_data_with_the_blocks() {
    for transform in [
        PreviewTransform::RotateClockwise,
        PreviewTransform::RotateCounterClockwise,
        PreviewTransform::MirrorX,
        PreviewTransform::MirrorZ,
    ] {
        let mut session = container_session();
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
            .compound("Storage")
            .unwrap();
        let min = compound_vec3(region.compound("Position").unwrap()).unwrap();
        let tiles = region.list("TileEntities").unwrap();
        assert_eq!(tiles.len(), 1, "{transform:?}");
        let NbtTag::Compound(chest) = tiles.first().unwrap() else {
            panic!("tile entity is not a compound");
        };
        let local = compound_vec3(chest).unwrap();
        let world = [min[0] + local[0], min[1] + local[1], min[2] + local[2]];
        assert_eq!(
            palette_at(&reimported, 0, world).name,
            "minecraft:chest",
            "{transform:?}"
        );
        let entities = region.list("Entities").unwrap();
        let NbtTag::Compound(entity) = entities.first().unwrap() else {
            panic!("entity is not a compound");
        };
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
        assert_eq!(reimported.manifest.entity_count, 1);
        assert_eq!(reimported.manifest.block_entity_count, 1);
    }
}
