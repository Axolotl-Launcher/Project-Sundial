// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_storage::GameLayout;

use super::*;

const ABC_SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

fn legacy_version(index: &str) -> Version {
    serde_json::from_value(serde_json::json!({
        "id": "b1.7.3",
        "assetIndex": { "id": index, "url": "" }
    }))
    .unwrap()
}

#[test]
fn a_flat_asset_copy_is_restored_from_its_hashed_object() {
    let root = tempfile::tempdir().unwrap();
    let object = root.path().join("assets/objects/a9").join(ABC_SHA1);
    std::fs::create_dir_all(object.parent().unwrap()).unwrap();
    std::fs::write(&object, b"abc").unwrap();
    let index: AssetIndexDocument = serde_json::from_slice(
        br#"{"map_to_resources":true,"objects":{"sound/a.ogg":{"hash":"a9993e364706816aba3e25717850c26c9cd0d89d","size":3}}}"#,
    )
    .unwrap();
    let game = GameDir::new(root.path(), GameLayout::Axolotl);

    let (restored, failures) =
        restore_flat_copies(&game, root.path(), &legacy_version("pre-1.6"), &index);

    assert_eq!(restored, 1);
    assert!(failures.is_empty());
    assert_eq!(
        std::fs::read(root.path().join("resources/sound/a.ogg")).unwrap(),
        b"abc"
    );
}

#[test]
fn a_flat_asset_without_its_object_is_not_materialised() {
    let root = tempfile::tempdir().unwrap();
    let index: AssetIndexDocument = serde_json::from_slice(
        br#"{"map_to_resources":true,"objects":{"sound/a.ogg":{"hash":"a9993e364706816aba3e25717850c26c9cd0d89d","size":3}}}"#,
    )
    .unwrap();
    let game = GameDir::new(root.path(), GameLayout::Axolotl);

    let (restored, failures) =
        restore_flat_copies(&game, root.path(), &legacy_version("pre-1.6"), &index);

    assert_eq!(restored, 0);
    assert!(failures.is_empty());
    assert!(!root.path().join("resources/sound/a.ogg").exists());
}

#[test]
fn a_version_without_an_asset_index_restores_nothing() {
    let root = tempfile::tempdir().unwrap();
    let version: Version = serde_json::from_value(serde_json::json!({ "id": "1.21" })).unwrap();
    let game = GameDir::new(root.path(), GameLayout::Axolotl);

    let (restored, failures) =
        restore_flat_copies(&game, root.path(), &version, &AssetIndexDocument::default());

    assert_eq!(restored, 0);
    assert!(failures.is_empty());
}
