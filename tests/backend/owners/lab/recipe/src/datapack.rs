// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::model::{CustomTag, TagEntryKind, TagValue};
use axlauncher_lab_minecraft::{JavaVersionId, PackFormatVersion};
use serde_json::json;
use std::io::Read;

fn version(name: &str) -> JavaVersionId {
    JavaVersionId::parse(name).expect("test version exists")
}

fn read_zip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|index| {
            let mut file = archive.by_index(index).unwrap();
            let mut content = Vec::new();
            file.read_to_end(&mut content).unwrap();
            (file.name().unwrap().to_string(), content)
        })
        .collect()
}

#[test]
fn creates_pack_mcmeta_with_legacy_and_ranged_pack_formats() {
    let legacy: Value = serde_json::from_str(&create_pack_mcmeta(
        PackFormatVersion::Single(48),
        PACK_DESCRIPTION,
    ))
    .unwrap();
    assert_eq!(legacy["pack"]["pack_format"], json!(48));
    let ranged: Value = serde_json::from_str(&create_pack_mcmeta(
        PackFormatVersion::MajorMinor {
            major: 107,
            minor: 1,
        },
        PACK_DESCRIPTION,
    ))
    .unwrap();
    assert_eq!(
        ranged["pack"],
        json!({
            "description": PACK_DESCRIPTION,
            "min_format": [107, 1],
            "max_format": [107, 1]
        })
    );
}

#[test]
fn creates_a_datapack_file_name_with_a_timestamp() {
    let timestamp = DatapackTimestamp {
        year: 2026,
        month: 1,
        day: 2,
        hour: 3,
        minute: 4,
        second: 5,
    };
    assert_eq!(
        create_datapack_file_name(version("1.21"), timestamp),
        "axolotl-recipes-1.21-20260102-030405.zip"
    );
}

#[test]
fn creates_a_description_listing_recipe_product_names_in_brackets() {
    assert_eq!(
        create_datapack_description(&["橡木活板门".to_string(), "闪长岩台阶".to_string()]),
        "Axolotl Recipe Generator\n[橡木活板门] [闪长岩台阶]"
    );
    assert_eq!(
        create_datapack_description(&["  ".to_string()]),
        "Axolotl Recipe Generator"
    );
}

#[test]
fn builds_datapack_files_with_versioned_recipe_and_tag_directories() {
    let files = create_datapack_files(
        version("1.21"),
        &[DatapackRecipe {
            name: "iron_bars".to_string(),
            json: json!({"type": "minecraft:crafting_shaped"}),
        }],
        &[DatapackTag {
            namespace: "crafting".to_string(),
            id: "my_tag".to_string(),
            values: vec![
                "minecraft:oak_planks".to_string(),
                "#minecraft:planks".to_string(),
            ],
        }],
        PACK_DESCRIPTION,
    )
    .unwrap();
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "pack.mcmeta",
            "pack.png",
            "data/crafting/recipe/iron_bars.json",
            "data/crafting/tags/item/my_tag.json",
        ]
    );
    let archive = read_zip(&create_datapack_zip(&files).unwrap());
    assert!(!archive[1].1.is_empty());
    let recipe: Value = serde_json::from_slice(&archive[2].1).unwrap();
    assert_eq!(recipe, json!({"type": "minecraft:crafting_shaped"}));
    let tag: Value = serde_json::from_slice(&archive[3].1).unwrap();
    assert_eq!(
        tag,
        json!({"replace": false, "values": ["minecraft:oak_planks", "#minecraft:planks"]})
    );
}

#[test]
fn uses_recipes_directory_before_1_21_and_rejects_1_12() {
    let files = create_datapack_files(
        version("1.20"),
        &[DatapackRecipe {
            name: "iron_bars".to_string(),
            json: json!({"type": "minecraft:crafting_shaped"}),
        }],
        &[],
        PACK_DESCRIPTION,
    )
    .unwrap();
    assert!(
        files
            .iter()
            .any(|file| file.path == "data/crafting/recipes/iron_bars.json")
    );
    assert!(create_datapack_files(version("1.12"), &[], &[], PACK_DESCRIPTION).is_err());
}

#[test]
fn custom_tags_convert_to_tag_files_with_nested_tag_prefixes() {
    let tags = create_tag_files(&[CustomTag {
        extra: std::collections::BTreeMap::new(),
        uid: "uid".to_string(),
        id: "mypack:ores".to_string(),
        values: vec![
            TagValue {
                extra: std::collections::BTreeMap::new(),
                kind: TagEntryKind::Item,
                id: "minecraft:iron_ore".to_string(),
            },
            TagValue {
                extra: std::collections::BTreeMap::new(),
                kind: TagEntryKind::Tag,
                id: "minecraft:gold_ores".to_string(),
            },
        ],
    }]);
    assert_eq!(
        tags,
        vec![DatapackTag {
            namespace: "mypack".to_string(),
            id: "ores".to_string(),
            values: vec![
                "minecraft:iron_ore".to_string(),
                "#minecraft:gold_ores".to_string(),
            ],
        }]
    );
}

#[test]
fn datapack_paths_allow_nested_resources_but_reject_unsafe_components() {
    let tag = DatapackTag {
        namespace: "example".into(),
        id: "ores/copper".into(),
        values: Vec::new(),
    };
    let pack = |tag| create_datapack_files(version("1.21"), &[], &[tag], PACK_DESCRIPTION);
    let files = pack(tag.clone()).unwrap();
    assert!(
        files
            .iter()
            .any(|file| file.path == "data/example/tags/item/ores/copper.json")
    );
    assert!(create_datapack_zip(&files).is_ok());
    assert_eq!(
        pack(DatapackTag {
            namespace: "bad/name".into(),
            ..tag.clone()
        }),
        Err(DatapackError::InvalidPath)
    );
    for path in [
        "..",
        "../outside",
        "ores/./coal",
        "a//b",
        "/absolute",
        r"a\b",
        "C:/root",
        "",
    ] {
        assert_eq!(
            pack(DatapackTag {
                id: path.into(),
                ..tag.clone()
            }),
            Err(DatapackError::InvalidPath)
        );
        let file = PackFile {
            path: path.into(),
            content: PackContent::Bytes(Vec::new()),
        };
        assert_eq!(
            create_datapack_zip(&[file]),
            Err(DatapackError::InvalidPath)
        );
    }
}

#[test]
fn datapack_names_respect_device_byte_and_duplicate_limits_after_json_suffix() {
    let tag = |id: &str| DatapackTag {
        namespace: "example".into(),
        id: id.into(),
        values: Vec::new(),
    };
    let pack =
        |tags: &[DatapackTag]| create_datapack_files(version("1.21"), &[], tags, PACK_DESCRIPTION);
    let valid = [tag(&"a".repeat(250))];
    let files = pack(&valid).unwrap();
    assert!(create_datapack_zip(&files).is_ok());
    assert_eq!(
        pack(&[tag(&"a".repeat(251))]),
        Err(DatapackError::InvalidPath)
    );
    let nested = "more/".repeat(820) + "leaf";
    for value in [
        "nul",
        "com1/name",
        "aux.ext",
        "bad./name",
        "ore/lpt9",
        &nested,
    ] {
        assert_eq!(
            pack(&[tag(value)]),
            Err(DatapackError::InvalidPath),
            "{value}"
        );
    }
    assert_eq!(
        pack(&[tag("ores"), tag("ores")]),
        Err(DatapackError::InvalidPath)
    );
    let file = |path: &str| PackFile {
        path: path.to_owned(),
        content: PackContent::Bytes(Vec::new()),
    };
    for path in [
        "con.json",
        "data/trailing.",
        "data/file ",
        "data/AUX",
        "data/dir/com8.dat",
    ] {
        assert_eq!(
            create_datapack_zip(&[file(path)]),
            Err(DatapackError::InvalidPath)
        );
    }
    assert_eq!(
        create_datapack_zip(&[file("pack.png"), file("pack.png")]),
        Err(DatapackError::InvalidPath)
    );
}

#[test]
fn java_26_4_archives_target_pack_format_129_while_26_3_remains_on_121() {
    let recipe = DatapackRecipe {
        name: "packed_ice".to_string(),
        json: json!({"type":"minecraft:crafting_shapeless","ingredients":["minecraft:packed_ice"],"result":{"id":"minecraft:ice"}}),
    };
    for (target, major) in [("26.4", 129), ("26.3", 121)] {
        let files = create_datapack_files(
            version(target),
            std::slice::from_ref(&recipe),
            &[],
            PACK_DESCRIPTION,
        )
        .unwrap();
        let archive = read_zip(&create_datapack_zip(&files).unwrap());
        let meta: Value = serde_json::from_slice(&archive[0].1).unwrap();
        assert_eq!(meta["pack"]["min_format"], json!([major, 0]));
        assert_eq!(meta["pack"]["max_format"], json!([major, 0]));
        assert_eq!(archive[2].0, "data/crafting/recipe/packed_ice.json");
        assert_eq!(
            serde_json::from_slice::<Value>(&archive[2].1).unwrap(),
            recipe.json
        );
    }
}
