// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde_json::json;

use super::*;

#[test]
fn a_loader_merge_preserves_custom_fields_and_game_arguments() {
    let vanilla = br#"{
        "id":"1.20.1",
        "time":"vanilla",
        "releaseTime":"original",
        "mainClass":"vanilla.Main",
        "minecraftArguments":"--username player --flag",
        "arguments":{"game":["vanilla"],"custom":[1]},
        "extra":{"base":3,"scalar":false},
        "libraries":[{"name":"org.lwjgl.lwjgl:lwjgl:2.9.4"},{"name":"example:base:1"}]
    }"#;
    let loader = br#"{
        "id":"loader",
        "time":"loader",
        "releaseTime":"loader",
        "mainClass":"loader.Main",
        "minecraftArguments":"--username player --nick player --flag --tweakClass tweak.One --tweakClass tweak.Two",
        "inheritsFrom":"1.20.1",
        "jar":"1.20.1",
        "_comment_":"recipe",
        "arguments":{"game":["loader"],"custom":[2]},
        "extra":{"loader":4,"scalar":true},
        "libraries":[{"name":"org.lwjgl:lwjgl:3.3.0"}]
    }"#;
    let bytes = native_version_document(
        vanilla,
        &VersionDocument::new(loader.to_vec()),
        "Custom",
        "1.20.1",
    )
    .unwrap();
    let document: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(document["id"], "Custom");
    assert_eq!(document["clientVersion"], "1.20.1");
    assert_eq!(document["time"], "vanilla");
    assert_eq!(document["releaseTime"], "original");
    assert_eq!(document["mainClass"], "loader.Main");
    assert_eq!(
        document["arguments"],
        json!({"game":["vanilla","loader"],"custom":[1,2]})
    );
    assert_eq!(
        document["extra"],
        json!({"base":3,"scalar":true,"loader":4})
    );
    assert_eq!(document["libraries"].as_array().unwrap().len(), 2);
    assert_eq!(document["libraries"][0]["name"], "example:base:1");
    assert_eq!(
        document["minecraftArguments"],
        "--username player --flag --nick player --tweakClass tweak.One --tweakClass tweak.Two"
    );
    for absent in ["inheritsFrom", "jar", "_comment_", "processors", "data"] {
        assert!(document.get(absent).is_none());
    }
}
