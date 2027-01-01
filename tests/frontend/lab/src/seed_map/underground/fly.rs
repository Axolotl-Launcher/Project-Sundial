// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::{
    Dimension, World,
    underground::{Textures, mesh::Layer, prepare},
};
use axlauncher_core::desktop::seed_map::underground::{AIR, STONE, VOLUME_SIDE, Volume, WATER};
use std::sync::Arc;

#[test]
fn submerged_camera_picks_the_first_enabled_entry_face() {
    let height = 32;
    let mut volume = Volume {
        origin: [-1, 0, -1],
        height,
        blocks: vec![STONE; VOLUME_SIDE * VOLUME_SIDE * height],
        surface: vec![None; VOLUME_SIDE * VOLUME_SIDE],
        truncated: false,
    };
    for (z, block) in [(6, AIR), (7, WATER), (8, WATER), (9, WATER)] {
        volume.blocks[(9 * VOLUME_SIDE + z + 1) * height + 10] = block;
    }
    let world = World::new("1", "1.21.3", Dimension::Overworld, 64).unwrap();
    let (faces, _) = prepare(&volume, world, &Textures::load().unwrap());
    let loaded = Loaded {
        faces: Arc::new(faces),
        truncated: false,
    };
    let chunks = HashMap::from([([0, 0], loaded)]);
    let mut eye = Camera {
        at: [8.5, 10.5, 3.5],
        yaw: 0.,
        pitch: 0.,
    };
    let terrain = Layer::Terrain.bit();
    let water = Layer::Water.bit();
    assert_eq!(target(eye, &chunks, terrain | water), Some([8, 10, 7]));
    assert_eq!(target(eye, &chunks, terrain), Some([8, 10, 10]));
    eye.at[2] = 7.5;
    assert_eq!(target(eye, &chunks, terrain | water), Some([8, 10, 10]));
    assert_eq!(target(eye, &chunks, water), None);
    eye.yaw = std::f32::consts::PI;
    assert_eq!(target(eye, &chunks, terrain | water), Some([8, 10, 5]));
}
