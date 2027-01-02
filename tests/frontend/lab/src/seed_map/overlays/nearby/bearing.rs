// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::seed_map::Feature;
use axlauncher_ui::size;

fn bearing(at: [i32; 2]) -> Bearing {
    Bearing::between(
        [0, 0],
        Marker {
            kind: Feature::Village,
            at,
            ship: None,
        },
    )
}

#[test]
fn the_compass_follows_minecraft_axes_in_all_eight_sectors() {
    let targets = [
        [0, -8],
        [6, -6],
        [8, -1],
        [5, 6],
        [0, 8],
        [-7, 7],
        [-9, 1],
        [-4, -4],
    ];
    for (index, target) in targets.into_iter().enumerate() {
        let heading = bearing(target);
        assert_eq!(heading.label, SECTORS[index]);
        let length = f32::from(heading.unit.x).hypot(f32::from(heading.unit.y));
        assert!((length - 1.).abs() < 1e-6);
    }
    assert_eq!(bearing([0, 0]).label, "seed-map.heading.here");
    assert_eq!(bearing([0, 0]).unit, Screen::default());
}

fn at(x: f32, y: f32) -> Screen {
    point(px(x), px(y))
}

#[test]
fn a_route_stops_before_the_panel_without_changing_its_angle() {
    let area = Bounds::new(at(80., 300.), size(px(640.), px(400.)));
    let from = area.center();
    for (dx, dz) in [(0., -512.), (123., 540.), (321., 0.), (-15_000., -128.)] {
        let guide = Guide::project(area, from, from + at(dx, dz)).unwrap();
        let offset = guide.end - from;
        let unit = guide.outward.unwrap();
        assert_eq!(guide.origin, Some(from));
        assert!(area.dilate(px(-20.)).contains(&guide.end));
        assert!(!area.dilate(px(-22.)).contains(&guide.end));
        assert!(
            (f32::from(offset.x) * f32::from(unit.y) - f32::from(offset.y) * f32::from(unit.x))
                .abs()
                < 1e-4
        );
    }
}

#[test]
fn off_map_origins_do_not_create_fake_routes_or_move_visible_targets() {
    let area = Bounds::new(at(80., 300.), size(px(640.), px(400.)));
    let target = at(635., 625.);
    let guide = Guide::project(area, at(0., 64.), target).unwrap();
    assert_eq!(guide.end, target);
    assert_eq!(guide.origin, None);
    assert_eq!(guide.outward, None);
    let guide = Guide::project(area, at(0., 64.), at(3000., 500.)).unwrap();
    assert_eq!(guide.origin, None);
    assert_eq!(guide.outward, Some(at(1., 0.)));
    let tiny = Bounds::new(at(0., 0.), size(px(95.), px(64.)));
    assert!(Guide::project(tiny, at(30., 30.), target).is_none());
}
