// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use fastnbt::{Value, nbt};
use flate2::{Compression, write::GzEncoder};
use std::io::Write;

fn write_level(folder: &Path, data: Value) {
    let bytes = fastnbt::to_bytes(&nbt!({ "Data": data })).unwrap();
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&bytes).unwrap();
    std::fs::write(
        ManagedFile::WorldLevelData.path(folder),
        gzip.finish().unwrap(),
    )
    .unwrap();
}

#[test]
fn modern_and_legacy_worlds_yield_seed_name_and_listed_version() {
    let folder = tempfile::tempdir().unwrap();
    write_level(
        folder.path(),
        nbt!({
            "LevelName": "Survival",
            "DataVersion": 3955_i32,
            "Version": { "Name": "1.21.1" },
            "WorldGenSettings": { "seed": -42_i64 },
        }),
    );
    let world = read_world(folder.path()).unwrap();
    let expected = ImportedWorld {
        name: "Survival".into(),
        seed: -42,
        version: Some("1.21.1"),
        large_biomes: false,
        enabled: Vec::new(),
        generator: SavedGenerator {
            data_version: Some(3955),
            dimensions: None,
        },
    };
    assert_eq!(world, expected);
    write_level(
        folder.path(),
        nbt!({ "RandomSeed": 7_i64, "DataVersion": 2230_i32, "Version": { "Name": "1.15.1" } }),
    );
    let legacy = read_world(folder.path()).unwrap();
    assert_eq!((legacy.seed, legacy.version), (7, Some("1.15.2")));
}

#[test]
fn ice_caves_release_imports_split_world_settings_at_the_data_version_boundary() {
    let folder = tempfile::tempdir().unwrap();
    let settings = ManagedFile::WorldGenSettings.path(folder.path());
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let seed = -9_007_199_254_740_993_i64;
    let bytes = fastnbt::to_bytes(&nbt!({ "data": { "seed": seed } })).unwrap();
    std::fs::write(settings, bytes).unwrap();
    for (version, expected) in [(5135_i32, "26.3"), (5136, "26.4")] {
        write_level(folder.path(), nbt!({ "DataVersion": version }));
        let world = read_world(folder.path()).unwrap();
        assert_eq!((world.seed, world.version), (seed, Some(expected)));
    }
}

#[test]
fn saved_pack_overlays_follow_the_world_even_between_map_releases() {
    let folder = tempfile::tempdir().unwrap();
    for (data_version, label, resources) in [
        (2860_i32, "1.18", 11800),
        (2975, "1.18.2", 11802),
        (3465, "1.20", 12000),
        (3578, "1.20", 12002),
        (3700, "1.20", 12003),
        (3837, "1.20.6", 12006),
        (4080, "1.21.3", 12103),
        (4435, "1.21.6", 12106),
        (4440, "1.21.6", 12107),
        (4554, "1.21.9", 12109),
        (4790, "26.1.2", 260102),
    ] {
        write_level(
            folder.path(),
            nbt!({"DataVersion": data_version, "WorldGenSettings": {"seed": 42_i64}}),
        );
        let world = read_world(folder.path()).unwrap();
        assert_eq!(world.version, Some(label));
        let version = super::super::version_code(label).unwrap();
        assert_eq!(world.generator.resource_version(version), resources);
    }
}

#[test]
fn every_data_version_label_is_a_listed_version() {
    for (_, label) in DATA_VERSIONS {
        assert!(super::super::versions().contains(label), "{label}");
    }
}

#[test]
fn a_world_without_a_seed_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    write_level(folder.path(), nbt!({ "LevelName": "Empty" }));
    let error = read_world(folder.path()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn metadata_limits_apply_before_and_after_decompression() {
    let raw = [0_u8; 65];
    assert_eq!(read_metadata(raw.as_slice(), 65).unwrap(), raw);
    assert_eq!(
        read_metadata(raw.as_slice(), 64).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );

    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&raw).unwrap();
    let compressed = gzip.finish().unwrap();
    assert_eq!(decompress(&compressed, 65).unwrap(), raw);
    assert_eq!(
        decompress(&compressed, 64).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
fn enabled_packs_retain_save_order_and_split_dimensions() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let settings = ManagedFile::WorldGenSettings.path(folder);
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let bytes = fastnbt::to_bytes(&nbt!({"data": {
        "seed": 12345_i64,
        "dimensions": {"minecraft:overworld":{"generator":{
            "settings":"minecraft:large_biomes",
            "biome_source":{"type":"minecraft:fixed","biome":"demo:glade"}
        }}}
    }}))
    .unwrap();
    std::fs::write(settings, bytes).unwrap();
    write_level(
        folder,
        nbt!({
            "DataVersion":5136_i32,
            "DataPacks":{
                "Enabled":["vanilla", "file/base.zip", "mod:injected", "file/top"],
                "Disabled":["file/ignored.zip"]
            }
        }),
    );
    let world = read_world(folder).unwrap();
    assert!(world.large_biomes);
    let root = ManagedFile::WorldDataPacks.path(folder);
    assert_eq!(
        enabled_paths(folder, &world.enabled).unwrap(),
        [root.join("base.zip"), root.join("top")]
    );
    let dimensions = world.generator.dimensions.unwrap();
    assert_eq!(
        dimensions["minecraft:overworld"]["generator"]["biome_source"]["biome"],
        "demo:glade"
    );
}

#[test]
fn saved_file_pack_names_are_single_components() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "file/",
        "file/.",
        "file/..",
        "file/../x",
        "file/C:\\x",
        "file//tmp",
        "file/sub/package.zip",
    ] {
        assert!(enabled_paths(dir.path(), &[name.into()]).is_err(), "{name}");
    }
}

#[test]
fn large_biomes_survives_both_legacy_save_formats() {
    let folder = tempfile::tempdir().unwrap();
    write_level(
        folder.path(),
        nbt!({"DataVersion":2230_i32,"RandomSeed":12345_i64,"generatorName":"largeBiomes"}),
    );
    assert!(read_world(folder.path()).unwrap().large_biomes);
    for flag in [0_i8, 1_i8] {
        write_level(
            folder.path(),
            nbt!({
                "DataVersion": 2730_i32,
                "WorldGenSettings": {
                    "seed":12345_i64,
                    "dimensions":{"minecraft:overworld":{"generator":{
                        "settings":"minecraft:overworld",
                        "biome_source":{"type":"minecraft:vanilla_layered","large_biomes":flag}
                    }}}
                }
            }),
        );
        assert_eq!(read_world(folder.path()).unwrap().large_biomes, flag == 1);
    }
}
