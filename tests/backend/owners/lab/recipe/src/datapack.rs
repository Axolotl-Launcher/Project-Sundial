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
        uid: "uid".to_string(),
        id: "mypack:ores".to_string(),
        values: vec![
            TagValue {
                kind: TagEntryKind::Item,
                id: "minecraft:iron_ore".to_string(),
            },
            TagValue {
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
