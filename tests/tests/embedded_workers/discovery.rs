// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise marker-only requests through the packaged worker.

use super::run;
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{Dimension, Feature, Region, Renderer, World, discovery::NearbySearch},
};

pub(super) fn nearby(renderer: &Renderer, data: &DataRoot) {
    let world = World::new("12345", "26.4", Dimension::Overworld, 64).unwrap();
    for ([x, z], expected) in [([608, 32], false), ([-6768, -2576], true)] {
        let region = Region {
            x,
            z,
            scale: 1,
            preview: false,
        };
        let point = [[x, z]; 2];
        let starts =
            run(renderer.structures_in(data, world, region, point, &[Feature::TrailRuins]))
                .unwrap();
        assert_eq!(
            starts.len(),
            usize::from(expected),
            "trail ruins at {x}, {z}"
        );
    }

    // Stop a live search between two regions. The same lane must accept the
    // next search, with no leaked results or dependency on the abandoned plan.
    let mut cancelled = NearbySearch::new(Feature::Mansion, [0; 2], 16384);
    run(renderer.scan_nearby(data, world, &mut cancelled)).unwrap();
    assert!(cancelled.next_region().is_some());
    drop(cancelled);

    for (kind, radius, nearest) in [
        (Feature::Outpost, 1024, Some([272, -960])),
        (Feature::TrailRuins, 1024, None),
        (Feature::TrailRuins, 4096, Some([1328, 336])),
        (Feature::Monument, 4096, Some([608, -1840])),
        (Feature::Mansion, 4096, None),
        (Feature::Mansion, 16384, Some([4656, 7056])),
    ] {
        let mut query = NearbySearch::new(kind, [0; 2], radius);
        while query.next_region().is_some() {
            run(renderer.scan_nearby(data, world, &mut query)).unwrap();
        }
        assert_eq!(query.hits().first().map(|m| m.at), nearest, "{kind:?}");
    }
}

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
