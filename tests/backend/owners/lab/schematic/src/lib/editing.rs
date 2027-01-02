// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn replace(doc: &PreviewSession, position: [i32; 3], target: &str) -> PreviewSession {
    let edit = PreviewBlockEdit {
        region_id: doc.regions()[0].id.clone(),
        position,
        palette_index: 0,
    };
    doc.edit(
        vec![edit],
        Some(parse_state_string(target)),
        EditMode::Replace {
            overrides: BTreeMap::new(),
        },
    )
    .unwrap()
}

fn round_trip(doc: &PreviewSession, litematic: bool) -> PreviewSession {
    let format = if litematic {
        ExportFormat::Litematic {
            default_author: "Test",
        }
    } else {
        ExportFormat::SpongeV3
    };
    let root = read_root(&export(doc, format).unwrap()).unwrap();
    if litematic {
        parse_litematic(root, String::new(), String::new(), None)
    } else {
        parse_sponge(root, String::new(), String::new(), None)
    }
    .unwrap()
}

#[test]
fn transforms_export_rotated_and_mirrored_states() {
    use PreviewTransform::*;
    for (source, rotated, mirrored) in [
        ("oak_log[axis=x]", "oak_log[axis=z]", "oak_log[axis=x]"),
        (
            "oak_fence[north=true,west=false]",
            "oak_fence[south=false,west=true]",
            "oak_fence[east=false,north=true]",
        ),
        (
            "oak_stairs[facing=east,shape=inner_left]",
            "oak_stairs[facing=north,shape=inner_left]",
            "oak_stairs[facing=west,shape=inner_right]",
        ),
        (
            "oak_sign[rotation=3]",
            "oak_sign[rotation=15]",
            "oak_sign[rotation=13]",
        ),
        (
            "rail[shape=south_east]",
            "rail[shape=north_east]",
            "rail[shape=south_west]",
        ),
    ] {
        let doc = replace(&container_session(), [8, 2, -4], source);
        for (operation, position, expected) in [
            (RotateClockwise, [8, 2, -2], rotated),
            (MirrorX, [10, 2, -4], mirrored),
        ] {
            let next = doc.transform(operation).unwrap();
            check_export(&next, position, expected);
        }
    }
}

fn check_export(doc: &PreviewSession, position: [i32; 3], expected: &str) {
    for format in [true, false] {
        let saved = round_trip(doc, format);
        assert_eq!(
            palette_at(&saved, 0, position).key(),
            parse_state_string(expected).key()
        );
    }
}

#[test]
fn invisible_blocks_survive_both_export_formats() {
    for name in ["barrier", "light[level=12]", "structure_void"] {
        let edited = replace(&container_session(), [8, 2, -4], name);
        check_export(&edited, [8, 2, -4], name);
    }
}

#[test]
fn changing_block_identity_removes_only_attached_data() {
    let mut root = container_litematic_fixture();
    let region = root
        .compound_mut("Regions")
        .unwrap()
        .compound_mut("Storage")
        .unwrap();
    for key in ["PendingBlockTicks", "PendingFluidTicks"] {
        region.list_mut(key).unwrap().push_tag(vec3(0, 0, 0));
    }
    let doc = parse_litematic(root, String::new(), String::new(), None).unwrap();
    let kept = replace(&doc, doc.min(), "chest[facing=east]");
    assert_eq!(kept.metadata().block_entity_count, 1);
    let edited = replace(&kept, doc.min(), "air");
    let saved = round_trip(&edited, true);
    let region = saved.litematic_region("Storage").unwrap();
    assert_eq!(saved.metadata().block_entity_count, 0);
    assert_eq!(saved.metadata().entity_count, 1);
    assert_eq!(doc.metadata().block_entity_count, 1);
    for key in ["PendingBlockTicks", "PendingFluidTicks"] {
        assert_eq!(region.list(key).unwrap().len(), 1);
    }
    for version in [2, 3] {
        let doc = parse_sponge(
            sponge_container_fixture(version),
            String::new(),
            String::new(),
            None,
        )
        .unwrap();
        let edited = replace(&doc, doc.min(), "stone");
        let saved = round_trip(&edited, false);
        assert_eq!(saved.metadata().block_entity_count, 0);
        assert_eq!(saved.metadata().entity_count, 1);
    }
}

#[test]
fn sparse_regions_and_overflowing_indices_are_rejected() {
    let mut regions = NbtCompound::new();
    for i in 0..4097 {
        let mut region = NbtCompound::new();
        region.put("Position", vec3(i * 16, 0, 0));
        region.put("Size", vec3(1, 1, 1));
        regions.put(i.to_string(), region);
    }
    assert!(
        validate_litematic_regions(&regions)
            .unwrap_err()
            .contains("region limit")
    );
    let mut budget = 1;
    let mut doc = container_session();
    let region = &mut doc.regions[0];
    region.set_block([16, 0, 0], 1, &mut budget).unwrap();
    assert!(region.set_block([32, 0, 0], 1, &mut budget).is_err());
    assert_eq!(region.block_at([32, 0, 0]), 0);
    assert!(read_varint(&mut &[128, 128, 128, 128, 16][..]).is_err());
    assert_eq!(
        read_varint(&mut &[255, 255, 255, 255, 15][..]).unwrap(),
        u32::MAX
    );
}

fn counts(doc: &PreviewSession) -> Vec<(&str, u64)> {
    doc.materials()
        .iter()
        .map(|m| (m.name.as_str(), m.count))
        .collect()
}

#[test]
fn material_lists_merge_states_and_keep_a_stable_order_across_edits() {
    use PreviewTransform::{RotateClockwise, RotateCounterClockwise};
    let original = container_session();
    assert_eq!(
        counts(&original),
        [("minecraft:stone", 4), ("minecraft:chest", 1)]
    );
    let same = replace(&original, [9, 2, -4], "minecraft:stone");
    assert_eq!(counts(&same), counts(&original));
    let a = replace(&same, [9, 2, -4], "minecraft:oak_log[axis=x]");
    let b = replace(&a, [10, 2, -4], "minecraft:oak_log[axis=z]");
    let expected = [
        ("minecraft:oak_log", 2),
        ("minecraft:stone", 2),
        ("minecraft:chest", 1),
    ];
    assert_eq!(counts(&b), expected);
    let rotated = b.transform(RotateClockwise).unwrap();
    let restored = rotated.transform(RotateCounterClockwise).unwrap();
    for doc in [&b, &rotated, &restored] {
        assert_eq!(counts(doc), expected);
        assert_eq!(doc.metadata().block_count, 5);
        assert_eq!(counts(&round_trip(doc, true)), expected);
        assert_eq!(counts(&round_trip(doc, false)), expected);
    }
    let deleted = replace(&restored, [8, 2, -4], "minecraft:air");
    assert_eq!(counts(&deleted), expected[..2]);
    assert_eq!(deleted.metadata().block_count, 4);
}
