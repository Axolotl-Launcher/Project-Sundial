// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn point(kind: Feature, at: [i32; 2]) -> Marker {
    Marker {
        kind,
        at,
        ship: None,
    }
}

fn nearest(kind: Feature, at: [i32; 2], radius: i32, starts: &[Marker]) -> Vec<Marker> {
    let mut query = NearbySearch::new(kind, at, radius);
    let mut last = Vec::new();
    while let Some(region) = query.next_region() {
        let candidates = starts
            .iter()
            .copied()
            .filter(|m| contains(region_bounds(region), m.at))
            .collect::<Vec<_>>();
        query.accept(&candidates);
        assert!(query.hits().starts_with(&last), "a visible result moved");
        last = query.hits().to_vec();
    }
    last
}

#[test]
fn covers_the_disk_across_negative_tile_edges_and_preserves_equal_distance_ties() {
    let kind = Feature::TrialChambers;
    let mut query = NearbySearch::new(kind, [0; 2], 4096);
    let mut points = (1..8).map(|x| point(kind, [-x, 0])).collect::<Vec<_>>();
    points.push(point(kind, [-512, 0]));
    points.push(point(kind, [512, 0]));
    query.accept(&points);
    assert_eq!(query.hits(), &points[..7]);
    assert!(query.next_region().is_some());
    while query.next_region().is_some() {
        query.accept(&points);
    }
    assert_eq!(query.hits(), &points[..8]);
    let (scanned, total) = query.progress();
    assert!(scanned < total);
}

#[test]
fn filters_the_circle_not_the_box_and_clips_to_the_world_limit() {
    let k = Feature::Mansion;
    let x = WORLD_LIMIT;
    let starts = [
        point(k, [x - 3, -x + 4]),
        point(k, [x - 3, -x + 4]),
        point(k, [x - 4, -x + 4]),
        point(k, [x + 1, -x]),
        point(k, [x, -x - 1]),
        point(Feature::Spawn, [x, -x]),
        point(k, [i32::MIN, i32::MAX]),
    ];
    assert_eq!(nearest(k, [x, -x], 5, &starts), [starts[0]]);
    let clamped = NearbySearch::new(k, [i32::MAX, i32::MIN], i32::MAX);
    assert_eq!(clamped.bounds(), [[x - 16384, -x], [x, -x + 16384]]);
}

#[test]
fn centered_first_region_can_finish_without_touching_distant_tiles() {
    let mut query = NearbySearch::new(Feature::Mineshaft, [-8192, 4096], 16384);
    assert!(query.progress().1 > 700);
    let starts = (0..12)
        .rev()
        .map(|i| point(Feature::Mineshaft, [-8192 + i, 4096]))
        .collect::<Vec<_>>();
    query.accept(&starts);
    assert!(query.next_region().is_none());
    assert_eq!(query.hits().len(), 8);
    assert_eq!(query.hits()[0].at, [-8192, 4096]);
    assert_eq!(query.progress().0, 1);
}

#[test]
fn nearest_matches_exhaustive_sorting_at_all_scales() {
    for kind in [Feature::Mansion, Feature::Monument, Feature::TrialChambers] {
        for radius in NEARBY_RADII {
            check_centers(kind, radius);
        }
    }
}

fn check_centers(kind: Feature, radius: i32) {
    for center in [[0, 0], [-65, 17], [-4097, -16383], [519571, -2323]] {
        check_sample(kind, radius, center);
    }
}

fn check_sample(kind: Feature, radius: i32, center: [i32; 2]) {
    let mut state = 5767_u32;
    let mut offset = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 12) as i32 % (4 * radius) - 2 * radius
    };
    let mut points = (0..400)
        .map(|_| point(kind, center.map(|v| v + offset())))
        .collect::<Vec<_>>();
    let actual = nearest(kind, center, radius, &points);
    let distance =
        |p: &Marker| i64::from(p.at[0] - center[0]).pow(2) + i64::from(p.at[1] - center[1]).pow(2);
    points.retain(|p| distance(p) <= i64::from(radius).pow(2));
    points.sort_by_key(|p| (distance(p), p.at));
    points.dedup();
    points.truncate(8);
    assert_eq!(actual, points);
}
