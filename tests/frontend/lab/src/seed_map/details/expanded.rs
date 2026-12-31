// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::{
    Feature, Marker, Pick,
    details::{
        projection::Pins,
        tests::{draw, trial},
    },
    tests::{map_button, map_window},
};
use axlauncher_ui::{Modifiers, size};
use gpui::{TestAppContext, VisualTestContext};

fn bind(window: &mut VisualTestContext, map: &Entity<SeedMap>) -> Entity<Inspector> {
    window.update(|window, cx| {
        let marker = Marker {
            kind: Feature::TrialChambers,
            at: [20, 16],
            ship: None,
        };
        let inputs = map.update(cx, |map, cx| map.inspector_inputs(marker, cx));
        let panel = cx.new(|cx| {
            let mut panel = Inspector::pending(inputs, marker, None, None, cx);
            panel.tab = Tab::Layout;
            panel.loaded(Ok(trial()), cx);
            panel
        });
        map.update(cx, |map, cx| {
            map.pin = Some(marker.at);
            map.pick = Pick::Feature(marker);
            map.bind_inspector(panel.clone(), window, cx);
            cx.notify();
        });
        panel
    })
}

fn toggle(window: &mut VisualTestContext) {
    let center = map_button(window, "structure-expand").center();
    window.simulate_click(center, Modifiers::default());
    draw(window);
    draw(window);
}

#[test]
fn escape_restores_the_same_layout_before_closing_the_inspector() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, map) = map_window(&app, true)?;
    window.simulate_resize(size(px(1420.), px(940.)));
    let panel = bind(&mut window, &map);
    window.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel.set_focus(Some(0), window, cx);
            panel.orbit.zoom = 1.5;
            panel.orbit.pan = [2., 1., 0.];
            panel.orbit.cut = Some(1);
            panel.redraw(cx);
        });
    });
    draw(&mut window);
    let bounds = || app.read(|cx| panel.read(cx).preview.get());
    let old = bounds();
    let pose = app.read(|cx| panel.read(cx).orbit);
    let camera = app.read(|cx| map.read(cx).camera);
    toggle(&mut window);
    assert!(bounds().size.width > old.size.width);
    assert!(app.read(|cx| panel.read(cx).orbit == pose));
    window.simulate_keystrokes("escape");
    draw(&mut window);
    app.read(|cx| {
        let map = map.read(cx);
        assert_eq!(map.details.as_ref(), Some(&panel));
        assert_eq!(map.camera.center, camera.center);
        assert_eq!(map.camera.scale, camera.scale);
        assert_eq!(map.part_focus, Some(0));
        let panel = panel.read(cx);
        assert_eq!(panel.tab, Tab::Layout);
        assert!(panel.expanded_width.is_none());
        assert!(panel.orbit == pose);
        assert_eq!(panel.preview.get().size, old.size);
    });
    window.simulate_keystrokes("escape");
    draw(&mut window);
    assert!(app.read(|cx| map.read(cx).details.is_none()));
    app.quit();
    Ok(())
}

#[test]
fn compact_preview_fits_after_resize_and_clicking_a_pin_reveals_its_inventory() -> gpui::Result<()>
{
    let app = TestAppContext::single();
    let (mut window, map) = map_window(&app, true)?;
    window.simulate_resize(size(px(640.), px(952.)));
    let panel = bind(&mut window, &map);
    window.update(|_, cx| {
        panel.update(cx, |panel, cx| {
            panel.orbit.plan = true;
            panel.orbit.pins = Pins::Containers;
            panel.redraw(cx);
        });
    });
    draw(&mut window);
    toggle(&mut window);
    for [width, height] in [[640., 952.], [1060., 570.], [515., 640.]] {
        window.simulate_resize(size(px(width), px(height)));
        draw(&mut window);
        draw(&mut window);
        let rect = app.read(|cx| panel.read(cx).preview.get());
        assert!(rect.size.width > px(250.));
        assert!(rect.left() >= px(0.) && rect.right() <= px(width));
        assert!(rect.top() >= px(0.) && rect.bottom() <= px(height));
        let ratio = f32::from(rect.size.width) / f32::from(rect.size.height);
        assert!((ratio - PREVIEW_ASPECT).abs() < 0.01);
    }
    toggle(&mut window);
    assert!(app.read(|cx| panel.read(cx).expanded_width.is_none()));
    toggle(&mut window);
    let center = app.read(|cx| panel.read(cx).preview.get().center());
    window.simulate_click(center, Modifiers::default());
    draw(&mut window);
    app.read(|cx| {
        assert!(map.read(cx).expanded_preview(cx).is_none());
        assert_eq!(panel.read(cx).tab, Tab::Loot);
    });
    app.quit();
    Ok(())
}
