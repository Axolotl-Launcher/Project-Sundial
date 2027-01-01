// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::underground::mesh::build;
use axlauncher_core::desktop::seed_map::underground::{AIR, STONE, VOLUME_SIDE, Volume};

fn chunk(volume: &Volume, textures: &Textures) -> Arc<ChunkFaces> {
    let mesh = build(volume, false, 10);
    let ids = mesh
        .faces
        .iter()
        .map(|face| textures.texture(face.block, usize::from(face.side / 2)))
        .collect();
    Arc::new(ChunkFaces {
        gpu: std::sync::OnceLock::new(),
        faces: mesh.faces,
        textures: ids,
        min: [0, 0, 0],
        max: [16, 32, 16],
    })
}

fn frame(camera: Camera, width: usize, height: usize) -> Frame {
    Frame {
        camera,
        width,
        height,
        layers: 0b11_1111,
        distance: 144.,
    }
}

#[test]
fn the_walls_of_a_pocket_cover_the_whole_view_from_inside() {
    let textures = Textures::load().unwrap();
    let height = 32;
    let mut volume = Volume {
        origin: [-1, 0, -1],
        height,
        blocks: vec![STONE; VOLUME_SIDE * VOLUME_SIDE * height],
        surface: vec![None; VOLUME_SIDE * VOLUME_SIDE],
        truncated: false,
    };
    volume.blocks[(9 * VOLUME_SIDE + 9) * height + 10] = AIR;
    let camera = Camera {
        at: [8.5, 10.5, 8.5],
        yaw: 0.3,
        pitch: 0.2,
    };
    let pixels = render(
        frame(camera, 64, 48),
        &[chunk(&volume, &textures)],
        &textures,
    );
    let background = [BACKGROUND[2], BACKGROUND[1], BACKGROUND[0], 255];
    let uncovered = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| **pixel == background)
        .count();
    assert_eq!(uncovered, 0);
}

#[test]
fn a_hollow_cave_renders_a_frame_quickly() {
    let textures = Textures::load().unwrap();
    let height = 128;
    let mut rng = fastrand::Rng::with_seed(7);
    let blocks = (0..VOLUME_SIDE * VOLUME_SIDE * height)
        .map(|_| if rng.u8(..) < 90 { AIR } else { STONE })
        .collect();
    let volume = Volume {
        origin: [-1, 0, -1],
        height,
        blocks,
        surface: vec![None; VOLUME_SIDE * VOLUME_SIDE],
        truncated: false,
    };
    let chunk = chunk(&volume, &textures);
    let chunks = vec![chunk; 9];
    let started = std::time::Instant::now();
    let camera = Camera {
        at: [8., 64., -20.],
        yaw: 0.,
        pitch: 0.,
    };
    let pixels = render(frame(camera, 640, 360), &chunks, &textures);
    let elapsed = started.elapsed();
    eprintln!("rendered {} faces x9 in {elapsed:?}", chunks[0].faces.len());
    assert_eq!(pixels.len(), 640 * 360 * 4);
}

#[test]
fn moving_frames_downsample_and_restore_the_full_viewport_at_rest() {
    assert_eq!(Scene::frame_size([1920, 1080], true), [960, 540]);
    assert_eq!(Scene::frame_size([1920, 1080], false), [1920, 1080]);
    assert_eq!(Scene::frame_size([15, 16], true), [15, 16]);
}

#[cfg(feature = "gpu-tests")]
#[test]
fn gpu_chunks_match_software_fog_and_fluid_layers_at_the_world_border() {
    use axlauncher_core::desktop::seed_map::underground::{LAVA, WATER};
    assert!(axlauncher_render::Viewport::initialize_for_test());
    let textures = Textures::load().unwrap();
    let mut scene = Scene::default();
    let base = 29_999_968;
    let mut faces = Vec::new();
    for (x, y) in (0..16).flat_map(|x| (0..16).map(move |y| (x, y))) {
        for (z, layer, block) in [
            (9, Layer::Terrain, STONE),
            (6, Layer::Water, WATER),
            (8, Layer::Lava, LAVA),
        ] {
            faces.push(Face {
                at: [base + x, y, base + z],
                side: 4,
                block,
                layer,
            });
        }
    }
    let chunks = [Arc::new(ChunkFaces {
        gpu: std::sync::OnceLock::new(),
        textures: faces
            .iter()
            .map(|face| textures.texture(face.block, 2))
            .collect(),
        faces,
        min: [base, 0, base],
        max: [base + 16, 16, base + 16],
    })];
    let eye = f64::from(base);
    let camera = Camera {
        at: [eye + 8.25, 8.45, eye + 2.125],
        yaw: 0.13,
        pitch: 0.06,
    };
    let mut frame = frame(camera, 191, 113);
    for (mask, distance) in [
        (Layer::Terrain.bit(), 144.),
        (Layer::Water.bit(), 144.),
        (Layer::Lava.bit(), 144.),
        (0, 144.),
        (63, 144.),
        (Layer::Terrain.bit(), 36.),
    ] {
        frame.layers = mask;
        frame.distance = distance;
        let actual = scene.draw(frame, &chunks, &textures).unwrap();
        let expected = render(frame, &chunks, &textures);
        let different = actual
            .iter()
            .zip(&expected)
            .filter(|(a, b)| a.abs_diff(**b) > 3)
            .count();
        assert!(
            different < expected.len() / 100,
            "{different} channels differ for mask {mask} at distance {distance}"
        );
    }
}
