// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use fastnbt::nbt;
use flate2::{Compression, write::GzEncoder};
use serde_json::json;
use std::{
    fs::{self, File},
    io::Write,
};
use zip::{ZipWriter, write::SimpleFileOptions};

const BIOME: &str = "data/demo/worldgen/biome/test.json";
const ROOM: &str = "data/demo/structure/room.nbt";
const POOL: &str = "data/demo/worldgen/template_pool/start.json";
const STRUCTURE: &str = "data/demo/worldgen/structure/tower.json";

fn read(paths: &[PathBuf], dimensions: Option<Value>) -> io::Result<Option<Value>> {
    let (files, request) = index(paths, 260400, 260400)?;
    let layout = request.map(|_| Layout {
        registry: "structure".to_owned(),
        active: vec![],
    });
    files.read(layout, dimensions)
}

fn archive(path: &Path, files: &[(&str, &[u8])]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for &(name, data) in files {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

fn put(root: &Path, name: &str, value: &Value) {
    let file = root.join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, value.to_string()).unwrap();
}

#[test]
fn folder_overlays_zip_and_data_only_jar_retain_priority() {
    let scratch = tempfile::tempdir().unwrap();
    let base = scratch.path().join("base");
    let extra = scratch.path().join("extra.zip");
    let jar = scratch.path().join("mod.jar");
    put(
        &base,
        "pack.mcmeta",
        &json!({"pack":{"pack_format": 48},
            "overlays":{"entries":[
                {"formats":[48, 94],"directory":"old"},
                {"min_format":[107, 1],"max_format":129,"directory":"current"},
                {"min_format":[129, 1],"max_format":130,"directory":"future"}
            ]}
        }),
    );
    put(&base, BIOME, &json!({"temperature":0}));
    for (number, prefix) in [(1, "old"), (2, "current"), (3, "future")] {
        put(
            &base,
            &format!("{prefix}/{BIOME}"),
            &json!({"temperature":number}),
        );
    }
    archive(
        &extra,
        &[
            ("pack.mcmeta", b"{}"),
            (BIOME, b"\xef\xbb\xbf{\"temperature\":4}"),
        ],
    );
    archive(
        &jar,
        &[
            ("example/Ignore.class", b"not bytecode"),
            (BIOME, br#"{"temperature":5}"#),
        ],
    );
    let paths = [base, extra, jar];
    for (version, overlay) in [(12101, 1), (12111, 1), (260200, 2), (260400, 2)] {
        let (index, request) = index(&paths, version, version).unwrap();
        let request = request.unwrap();
        assert_eq!(request["release"], version);
        assert_eq!(request["overlays"][0]["formats"], json!([48, 94]));
        assert_eq!(request["overlays"][1]["min_format"], json!([107, 1]));
        assert!(!request.to_string().contains("current"));
        let layout = Layout {
            registry: "structure".into(),
            active: vec![Some(overlay == 1), Some(overlay == 2), Some(false)],
        };
        let input = index.read(Some(layout), None).unwrap().unwrap();
        let packs = input["packs"].as_array().unwrap();
        let values: Vec<_> = packs
            .iter()
            .map(|p| p[BIOME]["temperature"].as_i64().unwrap())
            .collect();
        assert_eq!(values, [0, overlay, 4, 5]);
        assert!(packs.iter().all(|p| p.as_object().unwrap().len() == 1));
    }
    assert!(!scratch.path().join("example").exists());
}

#[test]
fn only_start_templates_are_read_and_named_anchors_survive_gzip() {
    let scratch = tempfile::tempdir().unwrap();
    let data = scratch.path().join("pools.zip");
    let room = fastnbt::to_bytes(&nbt!({
        "size":[9_i32, 12_i32, 7_i32],
        "blocks":[
            {"pos":[0_i32, 1_i32, 0_i32]},
            {"pos":[3_i32, 0_i32, 1_i32], "nbt":{"name":"demo:entry"}}
        ]
    }))
    .unwrap();
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&room).unwrap();
    archive(
        &data,
        &[
            ("pack.mcmeta", b"{}"),
            (
                STRUCTURE,
                br#"{"start_pool":"demo:start","start_jigsaw_name":"demo:entry"}"#,
            ),
            (
                POOL,
                br#"{"elements":[{"element":{"location":"demo:room"}}]}"#,
            ),
            (ROOM, &gz.finish().unwrap()),
            ("data/demo/structure/ignored.nbt", b"invalid"),
        ],
    );
    let dimensions = json!({"minecraft:overworld":{"generator":{"settings":"demo:custom"}}});
    let inputs = read(&[data], Some(dimensions.clone())).unwrap().unwrap();
    assert_eq!(inputs["dimensions"], dimensions);
    assert_eq!(
        inputs["packs"][1][ROOM],
        json!({"size":[9,12,7], "jigsaws":{"demo:entry":[3,0,1]}})
    );
    let mut budget = MIB;
    assert_eq!(
        template(room, false, &mut budget).unwrap(),
        json!([9, 12, 7])
    );
}

#[test]
fn compressed_start_uses_the_decoded_template_budget() {
    #[derive(serde::Serialize)]
    struct Room {
        size: [i32; 3],
        extra: fastnbt::ByteArray,
    }
    let raw = fastnbt::to_bytes(&Room {
        size: [45, 63, 45],
        extra: fastnbt::ByteArray::new(vec![0; MAX_ENTRY_BYTES]),
    })
    .unwrap();
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    gz.write_all(&raw).unwrap();
    let compressed = gz.finish().unwrap();
    assert!(compressed.len() < MAX_ENTRY_BYTES && raw.len() > MAX_ENTRY_BYTES);
    let mut budget = raw.len() + 1;
    assert_eq!(
        template(compressed.clone(), false, &mut budget).unwrap(),
        json!([45, 63, 45])
    );
    assert_eq!(budget, 1);
    assert!(template(compressed, false, &mut budget).is_err());
}

#[test]
fn a_replaced_vanilla_pool_loads_its_root_and_skips_shadowed_templates() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.zip");
    let last = dir.path().join("last.zip");
    archive(
        &first,
        &[
            ("pack.mcmeta", b"{}"),
            (STRUCTURE, br#"{"start_pool":"demo:start"}"#),
            (
                POOL,
                br#"{"elements":[{"element":{"location":"demo:unused"}}]}"#,
            ),
            ("data/demo/structure/unused.nbt", b"invalid"),
        ],
    );
    let room = fastnbt::to_bytes(&nbt!({"size":[5_i32, 13_i32, 5_i32]})).unwrap();
    archive(
        &last,
        &[
            ("pack.mcmeta", b"{}"),
            (STRUCTURE, br#"{"type":"minecraft:igloo"}"#),
            (
                "data/minecraft/worldgen/template_pool/trail_ruins/tower.json",
                br#"{"elements":[{"element":{"location":"demo:room"}}]}"#,
            ),
            (ROOM, &room),
        ],
    );
    let inputs = read(&[first, last], None).unwrap().unwrap();
    assert_eq!(inputs["packs"][2][ROOM], json!([5, 13, 5]));
}

#[test]
fn irrelevant_packs_are_ignored_and_invalid_active_inputs_report_the_resource() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    let paths = [base.to_owned()];
    assert!(read(&paths, None).is_err());
    put(base, "pack.mcmeta", &json!({"pack":{"pack_format": 94}}));
    put(base, "data/demo/recipe/stone.json", &json!({}));
    assert_eq!(read(&paths, None).unwrap(), None);
    put(base, BIOME, &json!({}));
    fs::write(base.join(BIOME), "{").unwrap();
    assert!(read(&paths, None).unwrap_err().to_string().contains(BIOME));
    assert!(bounded(&[0; 5][..], 4).is_err());
    assert!(read(&vec![base.to_owned(); 65], None).is_err());
}

#[test]
fn archives_and_overlays_cannot_escape_the_selected_root() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("unsafe.zip");
    archive(&path, &[("pack.mcmeta", b"{}"), ("../outside", b"ignored")]);
    assert!(read(&[path], None).is_err());
    for entry in [
        "../x",
        "/x",
        ".",
        "..",
        "a/../x",
        "C:\\escape",
        "a//b",
        "a\0b",
    ] {
        assert!(!safe_path(entry));
    }
    for directory in ["../x", "nested/path", "C:\\other", ".", "..", "x\0y"] {
        let meta = json!({"overlays":{"entries":[{"directory":directory, "formats":129}]}});
        put(dir.path(), "pack.mcmeta", &meta);
        let paths = [dir.path().to_owned()];
        let (files, _) = index(&paths, 260400, 260400).unwrap();
        let layout = Layout {
            registry: "structure".into(),
            active: vec![Some(true)],
        };
        assert!(files.read(Some(layout), None).is_err());
    }
}

#[cfg(unix)]
#[test]
fn symlinked_packs_and_resources_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("pack");
    put(&pack, "pack.mcmeta", &json!({}));
    let link = dir.path().join("linked");
    std::os::unix::fs::symlink(&pack, &link).unwrap();
    assert!(read(&[link], None).is_err());
    std::os::unix::fs::symlink(dir.path(), pack.join("data")).unwrap();
    assert!(read(&[pack], None).is_err());
}

#[test]
fn saved_dimensions_do_not_require_a_worldgen_resource_layer() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "pack.mcmeta", &json!({}));
    put(dir.path(), "data/demo/recipe/stone.json", &json!({}));
    let dimensions = json!({"minecraft:overworld":{"generator":{
        "type":"minecraft:noise","settings":"minecraft:overworld",
        "biome_source":{"type":"minecraft:fixed","biome":"minecraft:desert"}
    }}});
    for paths in [vec![], vec![dir.path().to_owned()]] {
        let input = read(&paths, Some(dimensions.clone())).unwrap().unwrap();
        assert_eq!(input["dimensions"], dimensions);
        assert_eq!(input["packs"], json!([]));
    }
}

#[test]
fn a_vanilla_start_can_be_replaced_by_nbt_alone() {
    let temp = tempfile::tempdir().unwrap();
    let tower = fastnbt::to_bytes(&nbt!({"size":[33_i32,13_i32,33_i32]})).unwrap();
    for (version, registry) in [(12006, "structures"), (260400, "structure")] {
        let path = temp.path().join(format!("tower-{version}.zip"));
        let key = format!("data/minecraft/{registry}/trail_ruins/tower/tower_1.nbt");
        archive(&path, &[("pack.mcmeta", b"{}"), (&key, &tower)]);
        let paths = [path];
        let (files, request) = index(&paths, version, version).unwrap();
        assert!(request.is_some());
        let layout = Layout {
            registry: registry.to_owned(),
            active: vec![],
        };
        let data = files.read(Some(layout), None).unwrap().unwrap();
        assert_eq!(data["packs"][0][&key], json!([33, 13, 33]));
    }
}

#[test]
fn overlay_plan_must_match_the_index_and_ignore_inactive_layers() {
    let temp = tempfile::tempdir().unwrap();
    let paths = [temp.path().to_owned()];
    let meta = json!({"overlays":{"entries":[{"formats":18,"directory":"v18"}]}});
    put(temp.path(), "pack.mcmeta", &meta);
    put(temp.path(), BIOME, &json!({"temperature":0}));
    let shadowed = temp.path().join("v18").join(BIOME);
    fs::create_dir_all(shadowed.parent().unwrap()).unwrap();
    fs::write(shadowed, b"invalid").unwrap();
    let run = |active| {
        let (files, request) = index(&paths, 12000, 12002).unwrap();
        let request = request.unwrap();
        assert_eq!(request["version"], 12000);
        assert_eq!(request["release"], 12002);
        files.read(
            Some(Layout {
                registry: "structures".into(),
                active,
            }),
            None,
        )
    };
    assert!(run(vec![]).is_err());
    assert!(run(vec![None]).is_err());
    assert!(run(vec![Some(false), Some(true)]).is_err());
    assert!(run(vec![Some(true)]).is_err());
    assert_eq!(
        run(vec![Some(false)]).unwrap().unwrap()["packs"][0][BIOME]["temperature"],
        0
    );
}
