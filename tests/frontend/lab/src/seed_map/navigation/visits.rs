// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::tests::{map_button, map_window};
use gpui::{Modifiers, TestAppContext};

#[test]
fn back_and_forward_restore_the_camera_and_pin_then_a_new_jump_branches() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    let start = [-10.25, 45.625];
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            let world = map.configured_world(map.dimension, cx).unwrap();
            map.activate_world(world, cx);
            map.pin = Some([-2, 33]);
            map.camera.move_to(start);
            map.camera.scale = 0.5;
            map.set_coordinates([19, 2], window, cx);
            map.go_to_coordinates(window, cx);
            map.camera.scale = 1.;
        })
    });
    window.run_until_parked();
    window.simulate_keystrokes("alt-left");
    app.read(|cx| {
        let map = panel.read(cx);
        assert_eq!(map.camera.center, start);
        assert_eq!(map.camera.scale, 0.5);
        assert_eq!(map.pin, Some([-2, 33]));
    });
    let forward = map_button(&mut window, "map-view-forward").center();
    window.simulate_click(forward, Modifiers::default());
    app.read(|cx| {
        let map = panel.read(cx);
        assert_eq!(map.camera.center, [19., 2.]);
        assert_eq!(map.camera.scale, 1.);
        assert_eq!(map.pin, Some([19, 2]));
    });
    window.simulate_keystrokes("alt-left");
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            map.spawn = Some([34, -4]);
            map.center_spawn(window, cx);
            assert_eq!(map.camera.center, [34., -4.]);
            assert_eq!(map.visits.back.len(), 1);
            assert!(map.visits.forward.is_empty());
        })
    });
    app.quit();
    Ok(())
}

#[test]
fn mouse_navigation_crosses_dimensions_without_submitting_the_seed_draft() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    let location = window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            let world = map.configured_world(map.dimension, cx).unwrap();
            map.activate_world(world, cx);
            map.destination = Some(Dimension::Nether);
            map.set_coordinates([-8, 120], window, cx);
            map.go_to_coordinates(window, cx);
            map.seed
                .update(cx, |field, cx| field.set_value("332", window, cx));
            map.camera.bounds.center()
        })
    });
    window.run_until_parked();
    for (direction, dimension) in [
        (NavigationDirection::Back, Dimension::Overworld),
        (NavigationDirection::Forward, Dimension::Nether),
    ] {
        let button = MouseButton::Navigate(direction);
        window.simulate_mouse_down(location, button, Modifiers::default());
        window.simulate_mouse_up(location, button, Modifiers::default());
        app.read(|cx| {
            let map = panel.read(cx);
            assert_eq!(map.dimension, dimension);
            assert_eq!(map.generated_seed.as_ref().unwrap().seed, "10292992");
            assert_eq!(map.seed.read(cx).value().as_ref(), "332");
        });
    }
    window.update(|_, cx| {
        panel.update(cx, |map, cx| {
            let world = map.configured_world(map.dimension, cx).unwrap();
            map.activate_world(world, cx);
            assert!(!map.has_visits());
        })
    });
    app.quit();
    Ok(())
}

#[test]
fn history_is_bounded_and_coalesces_duplicate_positions() {
    let mut visits = Visits::default();
    let world = World::new("1", "26.4", Dimension::Overworld, 128).unwrap();
    for x in 0..MAX_VISITS + 12 {
        let view = Visit {
            world,
            center: [x as f64, 0.],
            scale: 1.,
            pin: None,
            pick: Pick::Point,
            focus: None,
        };
        visits.record(view);
        visits.record(view);
    }
    assert_eq!(visits.back.len(), MAX_VISITS);
    assert_eq!(visits.back.front().unwrap().center, [12., 0.]);
}
