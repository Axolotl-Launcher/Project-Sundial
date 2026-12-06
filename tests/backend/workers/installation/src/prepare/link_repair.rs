// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_storage::{DataDir, ResourceLinker, ShareLinkPolicy};

fn register_portable_copy(data: &DataDir, root: &std::path::Path) {
    let registry = data
        .layers()
        .device_user()
        .join(".axolotl")
        .join("archives.json");
    fs::create_dir_all(registry.parent().unwrap()).unwrap();
    fs::write(
        &registry,
        serde_json::json!({
            "schema_version": 1,
            "archives": [{
                "archive_id": "aaaaaaaaaaaaaaaaaaaaaaaaaa",
                "root_path": root.to_string_lossy(),
                "executable_path": root.join("axlauncher").to_string_lossy(),
                "mode": "portable"
            }]
        })
        .to_string(),
    )
    .unwrap();
}

#[test]
fn a_missing_game_file_is_rebuilt_from_a_registered_portable_copy() {
    let temp = TempDir::new();
    let data = DataDir::isolated(temp.0.join("launcher")).unwrap();
    let game = data.game().clone();
    let root = temp.0.join("portable");
    fs::create_dir_all(root.join(".axolotl")).unwrap();
    register_portable_copy(&data, &root);
    let hash = "a9993e364706816aba3e25717850c26c9cd0d89d";
    let copy = root.join(".axolotl/share/assets/objects/a9").join(hash);
    fs::create_dir_all(copy.parent().unwrap()).unwrap();
    fs::write(&copy, b"abc").unwrap();
    let index_path = game.asset_path(AssetPath::Index("34"));
    fs::create_dir_all(index_path.parent().unwrap()).unwrap();
    fs::write(
        &index_path,
        format!(r#"{{"objects":{{"sound/a.ogg":{{"hash":"{hash}","size":3}}}}}}"#),
    )
    .unwrap();
    let version: Version = serde_json::from_value(serde_json::json!({
        "id":"1.21",
        "assetIndex":{"id":"34","url":""}
    }))
    .unwrap();
    let linker = ResourceLinker::new(
        ShareLinkPolicy::from_data_dir(&data).unwrap(),
        data.run_mode(),
    );

    let restored = axlauncher_install::prepare::outstanding_with_linker(
        &game,
        &version,
        &parse_local_index(
            &game,
            version.asset_index.as_ref().unwrap(),
            &fs::read(&index_path).unwrap(),
        )
        .unwrap(),
        &Target::host(),
        None,
        &linker,
    );

    assert!(restored.is_empty());
    assert_eq!(fs::read(game.asset_object(hash).unwrap()).unwrap(), b"abc");
}
