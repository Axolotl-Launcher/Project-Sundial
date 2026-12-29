// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise marker-only requests through the packaged worker.

use super::run;
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{Dimension, Feature, Region, Renderer, World},
};

pub(super) fn strongholds(renderer: &Renderer, data: &DataRoot) {
    let world = World::new("12345", "26.4", Dimension::Overworld, 64).unwrap();
    for (world, [x, z]) in [
        (world, [-18652, 13860]),
        (world.with_large_biomes(true), [-18604, 13892]),
        (world, [-18652, 13860]),
        (
            World::new("12345", "1.9.4", Dimension::Overworld, 64).unwrap(),
            [22260, -6972],
        ),
    ] {
        let region = Region {
            x,
            z,
            scale: 4,
            preview: false,
        };
        let area = [[x, z], [x, z]];
        let markers =
            run(renderer.structures_in(data, world, region, area, &[Feature::Stronghold])).unwrap();
        assert_eq!(markers.len(), 1, "last stronghold at {x}, {z}");
        assert_eq!(markers[0].at, [x, z]);
    }

    let old = World::new("12345", "1.8.9", Dimension::Overworld, 64).unwrap();
    let region = Region {
        x: -2048,
        z: -2048,
        scale: 16,
        preview: false,
    };
    let area = [[-2048; 2], [2047; 2]];
    let markers =
        run(renderer.structures_in(data, old, region, area, &[Feature::Stronghold])).unwrap();
    assert_eq!(markers.len(), 3);
    assert_eq!(markers[2].at, [980, 292]);
}
