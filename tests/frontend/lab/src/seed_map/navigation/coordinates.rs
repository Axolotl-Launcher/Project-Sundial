// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::tests::{map_button, map_window};
use gpui::{Modifiers, TestAppContext};

#[test]
fn pasting_into_z_previews_both_coordinates_but_switches_dimension_only_on_enter()
-> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    let command = "/execute in minecraft:the_nether run tp @s -168.50 68.3 133.32 -15.0 0.0";
    window.update(|window, cx| {
        let input = panel.read(cx).coordinates[1].clone();
        input.update(cx, |field, cx| {
            field.focus(window, cx);
            field.replace_all(command, window, cx);
        });
    });
    window.run_until_parked();
    app.read(|cx| {
        let map = panel.read(cx);
        assert_eq!(map.dimension, Dimension::Overworld);
        assert_eq!(map.camera.center, [0., 0.]);
        assert_eq!(map.coordinates[0].read(cx).value().as_ref(), "-169");
        assert_eq!(map.coordinates[1].read(cx).value().as_ref(), "133");
        assert_eq!(map.destination, Some(Dimension::Nether));
    });
    window.simulate_keystrokes("enter");
    app.read(|cx| {
        let map = panel.read(cx);
        assert_eq!(map.dimension, Dimension::Nether);
        assert_eq!(map.camera.center, [-169., 133.]);
        assert_eq!(map.pin, Some([-169, 133]));
        assert!(map.destination.is_none());
    });
    app.quit();
    Ok(())
}

#[test]
fn the_go_button_uses_the_edited_seed_and_rejects_relative_axes_without_losing_the_map()
-> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    window.update(|window, cx| {
        let seed = panel.read(cx).seed.clone();
        let x = panel.read(cx).coordinates[0].clone();
        seed.update(cx, |field, cx| field.replace_all("12345", window, cx));
        x.update(cx, |field, cx| {
            field.replace_all("/tp @s 10 ~ -12", window, cx)
        });
    });
    let go = map_button(&mut window, "map-go").center();
    window.simulate_click(go, Modifiers::default());
    let world = app.read(|cx| {
        let map = panel.read(cx);
        assert_eq!(map.pin, Some([10, -12]));
        assert_eq!(map.generated_seed.as_ref().unwrap().seed, "12345");
        map.world
    });
    window.update(|window, cx| {
        let x = panel.read(cx).coordinates[0].clone();
        x.update(cx, |field, cx| {
            field.replace_all("/tp @s ~ 80 10", window, cx)
        });
    });
    window.simulate_click(go, Modifiers::default());
    app.read(|cx| {
        let map = panel.read(cx);
        assert_eq!(map.world, world);
        assert_eq!(map.pin, Some([10, -12]));
        assert!(map.error.is_none());
    });
    app.quit();
    Ok(())
}

#[test]
fn changing_layers_keeps_the_fractional_center_and_ignores_a_partial_edit() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, false)?;
    window.update(|w, cx| {
        panel.update(cx, |map, cx| {
            let world = map.configured_world(map.dimension, cx).unwrap();
            map.activate_world(world, cx);
            let center = [9.65, -13.2];
            map.camera.move_to(center);
            map.coordinates[0].update(cx, |field, cx| field.set_value("-", w, cx));
            map.layers.toggle(crate::seed_map::Feature::Mansion);
            let next = map.configured_world(map.dimension, cx).unwrap();
            map.activate_world(next, cx);
            assert_ne!(world, next);
            assert_eq!(map.camera.center, center);
            assert!(map.error.is_none());
        })
    });
    app.quit();
    Ok(())
}
