// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Use the same snapshot for tiles, marker-only queries and a second worker lane.

use super::run;
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{
        DataPacks, Dimension, Feature, InvalidSlice, Layers, Region, Renderer, Tile, World,
        add_data_pack, discovery::NearbySearch,
    },
};
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc};

const REGION: Region = Region {
    x: -256,
    z: 0,
    scale: 4,
    preview: false,
};

fn write(root: &Path, path: &str, value: Value) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, value.to_string()).unwrap();
}

fn biomes(root: &Path) {
    write(
        root,
        "pack.mcmeta",
        json!({"pack":{"min_format":129,"max_format":129},
            "overlays":{"entries":[
                {"formats":[48,94],"directory":"earlier"},
                {"min_format":[107,1],"max_format":129,"directory":"current"},
                {"min_format":[129,1],"max_format":130,"directory":"future"}
            ]}
        }),
    );
    let entries = [
        ("demo:frost", [-0.35, -0.15, 0.05, -0.1, 0.0, 0.22]),
        ("demo:sun", [0.35, 0.15, 0.05, -0.1, 0.0, 0.22]),
        ("minecraft:plains", [0.0, 0.0, -0.35, 0.1, 0.15, -0.1]),
    ]
    .map(
        |(
            biome,
            [
                temperature,
                humidity,
                continentalness,
                erosion,
                depth,
                weirdness,
            ],
        )| {
            json!({"biome":biome, "parameters":{
                "temperature":temperature, "humidity":humidity, "continentalness":continentalness,
                "erosion":erosion, "depth":depth, "weirdness":weirdness, "offset":0
            }})
        },
    );
    write(
        root,
        "data/minecraft/dimension/overworld.json",
        json!({
            "generator":{
                "type":"minecraft:noise", "settings":"minecraft:overworld",
                "biome_source":{"type":"minecraft:multi_noise","biomes":entries}
            }
        }),
    );
    for (name, color) in [
        ("data/demo/worldgen/biome/sun.json", "#e7ad53"),
        ("earlier/data/demo/worldgen/biome/frost.json", "#000000"),
        ("current/data/demo/worldgen/biome/frost.json", "#76b6cd"),
        ("future/data/demo/worldgen/biome/frost.json", "#ffffff"),
    ] {
        write(
            root,
            name,
            json!({
                "effects":{"grass_color":color}
            }),
        );
    }
}

fn ruins(root: &Path) {
    write(
        root,
        "data/demo/tags/worldgen/biome/cold.json",
        json!({"values":["demo:frost"]}),
    );
    write(
        root,
        "data/demo/worldgen/structure/cold_ruins.json",
        json!({
            "type":"minecraft:jigsaw","biomes":"#demo:cold", "start_pool":"minecraft:trail_ruins/tower",
            "start_height":{"absolute":-15},"project_start_to_heightmap":"WORLD_SURFACE_WG"
        }),
    );
    write(
        root,
        "data/demo/worldgen/structure_set/ruins.json",
        json!({
            "placement":{"type":"minecraft:random_spread","spacing":28,"separation":8,"salt":83469867},
            "structures":[{"structure":"demo:cold_ruins","weight":1}]
        }),
    );
}

fn probe(data: &DataRoot, packs: Arc<DataPacks>, world: World, kind: Feature) {
    let renderer = Renderer::acquire(1).unwrap().with_data_packs(Some(packs));
    let mut search = NearbySearch::new(kind, [0; 2], 1024);
    while search.next_region().is_some() {
        run(renderer.scan_nearby(data, world, &mut search)).unwrap();
    }
    assert_eq!(search.hits()[0].at, [-224, 528]);
    assert_eq!(search.hits()[1].at, [256, 608]);
    let mismatch = run(renderer.render(data, world.with_large_biomes(true), REGION));
    assert!(matches!(mismatch, Err(InvalidSlice::Version)));
}

fn check_tile(tile: &Tile, id: u8, kind: Feature) {
    let (pixels, remainder) = tile.pixels.as_chunks::<4>();
    assert!(remainder.is_empty());
    let cold = pixels.iter().filter(|p| p[3] == id).count();
    assert_eq!(cold, 45_116);
    assert!(pixels.contains(&[0x76, 0xb6, 0xcd, id]));
    assert_eq!(tile.markers.len(), 4);
    assert!(tile.markers.iter().all(|m| m.kind == kind));
}

fn override_temperature(
    data: &DataRoot,
    packs: Arc<DataPacks>,
    world: World,
    mut renderer: Renderer,
    tile: &Tile,
) {
    let warm = tempfile::tempdir().unwrap();
    write(warm.path(), "pack.mcmeta", json!({}));
    write(
        warm.path(),
        "data/minecraft/worldgen/noise_settings/overworld.json",
        json!({"noise_router":{"temperature":0.8}}),
    );
    let next = run(add_data_pack(
        data,
        Some(&packs),
        warm.path().to_owned(),
        "26.4",
        false,
    ))
    .unwrap();
    assert_eq!(next.names().len(), 2);
    renderer = renderer.with_data_packs(Some(next));
    assert!(
        run(renderer.markers(data, world, REGION))
            .unwrap()
            .is_empty()
    );
    renderer = renderer.with_data_packs(Some(packs));
    assert_eq!(
        run(renderer.markers(data, world, REGION)).unwrap(),
        tile.markers
    );
    renderer = renderer.with_data_packs(None);
    assert!(
        run(renderer.markers(data, world, REGION))
            .unwrap()
            .is_empty()
    );
}

fn nether_markers(data: &DataRoot, base: &DataPacks, renderer: &Renderer) {
    // Sample the quadrant west of the origin. Region coordinates are in blocks.
    let region = Region { x: -1024, ..REGION };
    let world = World::new("12345", "26.4", Dimension::Nether, 64).unwrap();
    let mut layers = Layers::default();
    layers.set(Feature::NetherFossil, true);
    let fossils = world.with_layers(layers);
    let vanilla = Renderer::acquire(1).unwrap();
    let reference = run(vanilla.markers(data, fossils, region)).unwrap();
    assert_eq!(reference.len(), 152);
    assert_eq!(
        run(renderer.markers(data, fossils, region)).unwrap(),
        reference
    );

    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "pack.mcmeta", json!({}));
    write(
        dir.path(),
        "data/minecraft/dimension/the_nether.json",
        json!({"generator":{"type":"minecraft:noise","settings":"minecraft:nether",
            "biome_source":{"type":"minecraft:fixed","biome":"minecraft:nether_wastes"}}}),
    );
    let packs = run(add_data_pack(
        data,
        Some(base),
        dir.path().to_owned(),
        "26.4",
        false,
    ))
    .unwrap();
    let renderer = vanilla.with_data_packs(Some(packs));
    layers.set(Feature::NetherFossil, false);
    layers.set(Feature::Fortress, true);
    layers.set(Feature::Bastion, true);
    let markers = run(renderer.markers(data, world.with_layers(layers), region)).unwrap();
    assert_eq!(markers.len(), 5);
    assert_eq!(
        markers
            .iter()
            .filter(|m| m.kind == Feature::Fortress)
            .count(),
        2
    );
    assert!(
        markers
            .iter()
            .any(|m| m.at == [-672, 16] && m.kind == Feature::Bastion)
    );
}

fn other_dimensions(data: &DataRoot, base: &DataPacks) {
    let extra = tempfile::tempdir().unwrap();
    let path = extra.path();
    write(path, "pack.mcmeta", json!({}));
    write(
        path,
        "data/c/worldgen/biome_colors.json",
        json!({
            "demo:frost":{"r":10, "g":20, "b":30}
        }),
    );
    let source = json!({"type":"minecraft:multi_noise","biomes":[
        {"biome":"demo:frost","parameters":{"temperature":-0.5,"humidity":0,
            "continentalness":0,"erosion":0,"depth":0,"weirdness":0,"offset":0}},
        {"biome":"demo:sun","parameters":{"temperature":0.5,"humidity":0,
            "continentalness":0,"erosion":0,"depth":0,"weirdness":0,"offset":0}}
    ]});
    for (name, heat) in [("the_nether", -0.5), ("the_end", 0.5)] {
        write(
            path,
            &format!("data/minecraft/dimension/{name}.json"),
            json!({
                "generator":{"type":"minecraft:noise","biome_source":source,
                    "settings":{"noise_router":{"temperature":heat, "erosion":0}}}
            }),
        );
    }
    let packs = run(add_data_pack(
        data,
        Some(base),
        path.to_owned(),
        "26.4",
        false,
    ))
    .unwrap();
    let renderer = Renderer::acquire(1)
        .unwrap()
        .with_data_packs(Some(packs.clone()));
    for (dim, name, color) in [
        (Dimension::Nether, "demo:frost", [10, 20, 30]),
        (Dimension::End, "demo:sun", [0xe7, 0xad, 0x53]),
    ] {
        let biome = packs.biomes(dim).find(|b| b.name == name).unwrap();
        let world = World::new("12345", "26.4", dim, 64)
            .unwrap()
            .with_terrain(false, false);
        let region = Region { scale: 1, ..REGION };
        let tile = run(renderer.render(data, world, region)).unwrap();
        let expected = [color[0], color[1], color[2], biome.id];
        assert!(
            tile.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == expected)
        );
    }
}

// A replacement set is enumerated by the native pack engine, even when its
// namespace is minecraft and the old vanilla config is Overworld-only.
fn relocated_pyramids(data: &DataRoot) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "pack.mcmeta",
        json!({"pack":{"min_format":129,"max_format":129}}),
    );
    write(
        root,
        "data/minecraft/dimension/the_nether.json",
        json!({"generator":{
            "type":"minecraft:noise", "settings":"minecraft:nether",
            "biome_source":{"type":"minecraft:fixed","biome":"minecraft:crimson_forest"}
        }}),
    );
    write(
        root,
        "data/minecraft/worldgen/structure/desert_pyramid.json",
        json!({
            "type":"minecraft:jigsaw", "biomes":"minecraft:crimson_forest",
            "start_pool":"minecraft:bastion/starts", "start_height":{"absolute":32}
        }),
    );
    write(
        root,
        "data/minecraft/worldgen/structure_set/desert_pyramids.json",
        json!({
            "placement":{"type":"minecraft:random_spread","spacing":2,"separation":1,"salt":1},
            "structures":[{"structure":"minecraft:desert_pyramid","weight":1}]
        }),
    );
    let packs = run(add_data_pack(data, None, root.to_owned(), "26.4", false)).unwrap();
    let kind = packs.features(Dimension::Nether).next().unwrap();
    assert_eq!(
        packs.structure(kind).unwrap().name,
        "minecraft:desert_pyramid"
    );
    let renderer = Renderer::acquire(1).unwrap().with_data_packs(Some(packs));
    let world = World::new("12345", "26.4", Dimension::Nether, 64).unwrap();
    let starts =
        run(renderer.structures_in(data, world, REGION, [[-256, 0], [-193, 63]], &[kind])).unwrap();
    let mut points = starts.iter().map(|m| m.at).collect::<Vec<_>>();
    points.sort_unstable();
    assert_eq!(points, [[-256, 0], [-256, 32], [-224, 0], [-224, 32]]);
}

pub(super) fn verify(data: &DataRoot) {
    relocated_pyramids(data);
    let folder = tempfile::tempdir().unwrap();
    biomes(folder.path());
    ruins(folder.path());
    let packs = run(add_data_pack(
        data,
        None,
        folder.path().to_owned(),
        "26.4",
        false,
    ))
    .unwrap();
    assert!(!packs.estimated() && !packs.incomplete());
    assert_eq!(packs.biomes(Dimension::Overworld).count(), 2);
    assert_eq!(packs.biomes(Dimension::Nether).count(), 0);
    assert!(packs.possible(1, Dimension::Overworld)); // plains
    assert!(!packs.possible(4, Dimension::Overworld)); // forest
    let frost = packs
        .placed_biomes()
        .find(|b| b.name == "demo:frost")
        .unwrap();
    assert_eq!(frost.color, 0x76b6cd);
    let kind = packs.features(Dimension::Overworld).next().unwrap();
    assert_eq!(packs.structure(kind).unwrap().name, "demo:cold_ruins");
    assert!(packs.features(Dimension::End).next().is_none());
    let mut layers = Layers::default();
    layers.set(kind, true);
    let world = World::new("12345", "26.4", Dimension::Overworld, 64)
        .unwrap()
        .with_layers(layers)
        .with_terrain(false, false);
    let renderer = Renderer::acquire(0)
        .unwrap()
        .with_data_packs(Some(packs.clone()));
    let tile = run(renderer.render(data, world, REGION)).unwrap();
    check_tile(&tile, frost.id, kind);
    nether_markers(data, &packs, &renderer);
    other_dimensions(data, &packs);
    assert_eq!(
        tile.markers,
        run(renderer.markers(data, world, REGION)).unwrap()
    );
    probe(data, packs.clone(), world, kind);
    override_temperature(data, packs, world, renderer, &tile);
}
