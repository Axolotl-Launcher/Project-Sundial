// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::details::{
    projection::Target,
    tests::{chamber_window, draw, trial},
};
use axlauncher_ui::{Modifiers, MouseButton, size};
use gpui::TestAppContext;

#[test]
fn projected_axes_match_cardinal_directions_and_do_not_overlap() {
    let orbit = Orbit {
        yaw: 0.,
        pitch: 0.,
        ..Orbit::default()
    };
    let front = project(orbit);
    let tip = |label| front.iter().find(|a| a.label == label).unwrap().tip;
    assert_eq!(tip("X"), point(px(RADIUS), px(0.)));
    assert_eq!(tip("Y"), point(px(0.), px(-RADIUS)));
    assert_eq!(tip("Z"), point(px(0.), px(0.)));
    assert!(!labels(&front)[2]);

    for turn in -16..=16 {
        let yaw = turn as f32 * std::f32::consts::PI / 16.;
        for pitch in [-1.55, -0.72, 0., 0.57, 1.55] {
            let view = project(Orbit {
                yaw,
                pitch,
                ..orbit
            });
            assert!(view[0].depth <= view[1].depth && view[1].depth <= view[2].depth);
            assert!(labels(&view).into_iter().filter(|show| *show).count() >= 2);
        }
    }
}

#[test]
fn an_approaching_pin_fades_the_indicator_before_they_intersect() {
    for w in [256., 440., 640., 960.] {
        let size = size(px(w), px(w * 0.75));
        let scale = w / WIDTH as f32;
        let center = MARGIN + SIDE / 2.;
        let opacity = |distance: f32| {
            let hit = PinHit {
                target: Target::Container(3),
                center: [(w - center - distance) / scale, (w * 0.75 - center) / scale],
                color: 0,
                selected: false,
            };
            clearance(&[hit], size)
        };
        let edge = SIDE / 2. + 10. * scale;
        assert_eq!(opacity(0.), 0.);
        assert_eq!(opacity(edge - 1.), 0.);
        assert!((opacity(edge + 8.) - 0.5).abs() < 0.001);
        assert_eq!(opacity(edge + 18.), 1.);
        assert_eq!(clearance(&[], size), 1.);
    }
}

#[test]
fn orbit_indicator_preserves_preview_size_and_passes_drags_through() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.simulate_resize(size(px(420.), px(880.)));
    draw(&mut window);
    let (area, yaw) = window.update(|_, cx| {
        panel.update(cx, |view, cx| {
            assert!(view.world_axes(cx).is_none());
            view.orbit.plan = false;
            view.redraw(cx);
            (view.preview.get(), view.orbit.yaw)
        })
    });
    draw(&mut window);
    let indicator = window
        .debug_bounds("structure-world-axes")
        .expect("visible orientation");
    assert!(area.contains(&indicator.origin));
    assert!(area.contains(&indicator.bottom_right()));
    let start = indicator.center();
    let end = start - point(px(28.), px(0.));
    let modifiers = Modifiers::default();
    window.simulate_mouse_down(start, MouseButton::Left, modifiers);
    window.simulate_mouse_move(end, MouseButton::Left, modifiers);
    window.simulate_mouse_up(end, MouseButton::Left, modifiers);
    draw(&mut window);
    app.read(|cx| {
        let view = panel.read(cx);
        assert_eq!(view.preview.get(), area);
        assert!(view.orbit.yaw > yaw);
    });
    app.quit();
    Ok(())
}
