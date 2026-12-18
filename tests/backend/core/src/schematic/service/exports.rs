// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn version_2_payloads_that_contain_data_are_still_wrapped() {
    let session = parse_sponge(
        sponge_v2_fixture_with_data_payload(),
        "fixture.schem".into(),
        "fixture.schem".into(),
        None,
    )
    .unwrap();
    let exported = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    let schematic = exported.compound("Schematic").unwrap();
    let entity = list_compound(schematic.list("Entities").unwrap(), 0);
    assert_eq!(entity.text("Id").unwrap(), "minecraft:hopper_minecart");
    // The whole version 2 payload moves under the wrapper, including the
    // field that happens to be called `Data`.
    let data = entity.compound("Data").unwrap();
    assert_eq!(data.text("CustomName").unwrap(), "Cart");
    assert_eq!(data.compound("Data").unwrap().int("value").unwrap(), 1);
    let litematic = read_root(&export_litematic(&session).unwrap()).unwrap();
    let region = litematic
        .compound("Regions")
        .unwrap()
        .compound("Main")
        .unwrap();
    let converted = list_compound(region.list("Entities").unwrap(), 0);
    // Converting must not mistake the payload's `Data` for the payload.
    assert_eq!(converted.text("CustomName").unwrap(), "Cart");
}

#[test]
fn sign_text_and_nested_item_data_survive_litematic_exports() {
    let session = parse_litematic(
        sign_litematic_fixture(),
        "fixture.litematic".into(),
        "fixture.litematic".into(),
        None,
    )
    .unwrap();
    let exported = read_root(&export_litematic(&session).unwrap()).unwrap();
    let tiles = exported
        .compound("Regions")
        .unwrap()
        .compound("Signs")
        .unwrap()
        .list("TileEntities")
        .unwrap();
    assert_sign_payload(find_tile(tiles, "minecraft:oak_sign"));
    assert_chest_payload(find_tile(tiles, "minecraft:chest"));

    // The same session written as Sponge keeps the payload under `Data`.
    let sponge = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    let entries = sponge
        .compound("Schematic")
        .unwrap()
        .compound("Blocks")
        .unwrap()
        .list("BlockEntities")
        .unwrap();
    assert_sign_payload(
        find_tile(entries, "minecraft:oak_sign")
            .compound("Data")
            .unwrap(),
    );
    assert_chest_payload(
        find_tile(entries, "minecraft:chest")
            .compound("Data")
            .unwrap(),
    );
}

#[test]
fn sign_text_and_nested_item_data_survive_sponge_exports() {
    let session = parse_sponge(
        sign_sponge_v2_fixture(),
        "fixture.schem".into(),
        "fixture.schem".into(),
        None,
    )
    .unwrap();
    let sponge = read_root(&export_sponge_v3(&session).unwrap()).unwrap();
    let entries = sponge
        .compound("Schematic")
        .unwrap()
        .compound("Blocks")
        .unwrap()
        .list("BlockEntities")
        .unwrap();
    assert_sign_payload(
        find_tile(entries, "minecraft:oak_sign")
            .compound("Data")
            .unwrap(),
    );
    assert_chest_payload(
        find_tile(entries, "minecraft:chest")
            .compound("Data")
            .unwrap(),
    );

    let litematic = read_root(&export_litematic(&session).unwrap()).unwrap();
    let tiles = litematic
        .compound("Regions")
        .unwrap()
        .compound("Main")
        .unwrap()
        .list("TileEntities")
        .unwrap();
    assert_sign_payload(find_tile(tiles, "minecraft:oak_sign"));
    assert_chest_payload(find_tile(tiles, "minecraft:chest"));
}

#[test]
fn sponge_block_entities_with_a_float_position_keep_their_payload() {
    let mut root = sign_sponge_v2_fixture();
    let entities = root.list_mut("BlockEntities").unwrap();
    let Some(NbtTag::Compound(chest)) = entities.get_mut(1) else {
        panic!("fixture has no chest");
    };
    let mut position = NbtList::new();
    for value in [1.0f64, 0.0, 0.0] {
        position.push_tag(value);
    }
    chest.put("Pos", position);
    let session = parse_sponge(root, "fixture.schem".into(), "fixture.schem".into(), None).unwrap();
    let litematic = read_root(&export_litematic(&session).unwrap()).unwrap();
    let tiles = litematic
        .compound("Regions")
        .unwrap()
        .compound("Main")
        .unwrap()
        .list("TileEntities")
        .unwrap();
    let chest = find_tile(tiles, "minecraft:chest");
    // The entry has to survive at all: a float `Pos` used to make the
    // conversion skip it, taking the container contents with it.
    assert_chest_payload(chest);
    // Litematic tile positions are local to the region, so the Sponge
    // `Offset` does not apply; the int-array chest lands on the same cell.
    assert_eq!(compound_vec3(chest).unwrap(), [1, 0, 0]);
}

#[test]
fn rotations_are_reversible_and_update_dimensions() {
    let mut session = parse_sponge(
        sponge_fixture(3),
        "fixture.schem".to_string(),
        "fixture.schem".to_string(),
        None,
    )
    .unwrap();
    session
        .apply_transform(PreviewTransform::RotateClockwise)
        .unwrap();
    assert_eq!(session.manifest.size, [1, 1, 2]);
    assert_eq!(palette_at(&session, 0, [-4, 8, 3]).name, "minecraft:stone");
    session
        .apply_transform(PreviewTransform::RotateCounterClockwise)
        .unwrap();
    assert_eq!(session.manifest.size, [2, 1, 1]);
    assert_eq!(palette_at(&session, 0, [-4, 8, 2]).name, "minecraft:stone");
}

#[test]
fn malformed_gzip_and_invalid_sponge_palette_indices_fail() {
    assert!(read_root(&[0x1f, 0x8b, 0, 1, 2]).is_err());
    let mut fixture = sponge_fixture(2);
    fixture.put("BlockData", byte_array(vec![2, 0]));
    assert!(
        parse_sponge(
            fixture,
            "invalid.schem".to_string(),
            "invalid.schem".to_string(),
            None,
        )
        .is_err()
    );
}

#[test]
fn cancelled_parse_requests_stop_before_work() {
    let cancellation = AtomicBool::new(true);
    assert_eq!(
        ensure_not_cancelled(Some(&cancellation)).unwrap_err(),
        "Schematic preview request was cancelled"
    );
}

#[test]
fn extreme_palette_and_coordinate_declarations_are_rejected() {
    assert!(validate_palette_size(MAX_PALETTE_ENTRIES + 1).is_err());
    assert!(signed_region_bounds([i32::MAX, 0, 0], [2, 1, 1]).is_err());
    assert!(checked_region_max([i32::MAX, 0, 0], [2, 1, 1]).is_err());
    let mut regions = NbtCompound::new();
    for name in ["First", "Second"] {
        let mut region = NbtCompound::new();
        region.put("Position", vec3(0, 0, 0));
        region.put("Size", vec3(4_000, 4_000, 5));
        regions.put(name, region);
    }
    assert!(validate_litematic_regions(&regions).is_err());
    let mut region = NbtCompound::new();
    region.put("Size", vec3(i32::MAX, i32::MAX, i32::MAX));
    let mut regions = NbtCompound::new();
    regions.put("huge", region);
    let mut root = NbtCompound::new();
    root.put("Regions", regions);
    let bytes = fastnbt::to_bytes(&root).unwrap();
    let temp = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(temp.path(), bytes).unwrap();
    assert!(open(temp.path(), &AtomicBool::new(false)).is_err());
}
