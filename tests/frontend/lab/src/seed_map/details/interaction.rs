// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{
    Tab,
    tests::{chamber_window, draw, fixture, trial},
};
use super::*;
use axlauncher_ui::{Entity, Modifiers, ScrollDelta, point, px, size};
use gpui::{TestAppContext, VisualTestContext};

fn orbit_window(app: &TestAppContext) -> gpui::Result<(VisualTestContext, Entity<Inspector>)> {
    let mut layout = fixture();
    layout.insight.supported = true;
    let (mut window, panel) = chamber_window(app, layout, None)?;
    window.simulate_resize(size(px(460.), px(900.)));
    draw(&mut window);
    window.update(|_, cx| {
        panel.update(cx, |view, cx| {
            view.orbit.plan = false;
            view.orbit.zoom = 1.35;
            view.redraw(cx);
        });
    });
    draw(&mut window);
    app.read(|cx| assert!(panel.read(cx).preview.get().size.width > px(0.)));
    Ok((window, panel))
}

fn scroll(window: &mut VisualTestContext, position: Point<Pixels>) {
    window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0., 2.)),
        ..Default::default()
    });
}

#[test]
fn orbit_follows_the_pointer_outside_the_pane_and_ignores_accidental_scroll() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = orbit_window(&app)?;
    let (bounds, orbit, pivot) = app.read(|cx| {
        let view = panel.read(cx);
        (
            view.preview.get(),
            view.orbit,
            view.frame.as_ref().unwrap().rotation_pan,
        )
    });
    assert_ne!(pivot, orbit.pan);
    let start = bounds.center() + point(px(30.), px(10.));
    let modifiers = Modifiers::default();
    window.simulate_mouse_down(start, MouseButton::Left, modifiers);
    draw(&mut window);
    scroll(&mut window, start);
    let inside = start - point(px(45.), px(0.));
    window.simulate_mouse_move(inside, MouseButton::Left, modifiers);
    draw(&mut window);
    let middle = app.read(|cx| panel.read(cx).orbit);
    assert_eq!(middle.zoom, orbit.zoom);
    assert_eq!(middle.pan, pivot);
    assert!(middle.yaw > orbit.yaw);
    let outside = point(bounds.left() - px(3.), start.y);
    window.simulate_mouse_move(outside, MouseButton::Left, modifiers);
    draw(&mut window);
    let final_pose = app.read(|cx| panel.read(cx).orbit);
    assert!(final_pose.yaw > middle.yaw);
    assert_eq!(final_pose.pan, pivot);
    assert_eq!(final_pose.zoom, orbit.zoom);
    window.simulate_mouse_up(outside, MouseButton::Left, modifiers);
    draw(&mut window);
    app.read(|cx| assert!(panel.read(cx).drag.is_none()));
    scroll(&mut window, start);
    draw(&mut window);
    app.read(|cx| assert!(panel.read(cx).orbit.zoom > orbit.zoom));
    app.quit();
    Ok(())
}

fn down(position: Point<Pixels>) -> MouseDownEvent {
    MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    }
}

#[test]
fn a_second_grab_uses_the_visible_surface_even_with_an_unfinished_frame() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = orbit_window(&app)?;
    let (start, shown, pivot) = window.update(|window, cx| {
        panel.update(cx, |view, cx| {
            let start = view.preview.get().center();
            let frame = view.frame.as_ref().unwrap();
            let (shown, pivot) = (frame.orbit, frame.rotation_pan);
            view.orbit.yaw += 0.8;
            view.orbit.pan = [1., 2., 3.];
            view.redraw(cx);
            assert!(view.rendering.is_some());
            view.start(&down(start), window, cx);
            assert!(view.rendering.is_none());
            (start, shown, pivot)
        })
    });
    draw(&mut window);
    app.read(|cx| assert!(panel.read(cx).frame.as_ref().unwrap().orbit == shown));
    let next = start + point(px(12.), px(0.));
    window.simulate_mouse_move(next, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_up(next, MouseButton::Left, Modifiers::default());
    draw(&mut window);
    app.read(|cx| {
        let view = panel.read(cx);
        assert!(view.orbit.yaw < shown.yaw);
        assert_eq!(view.orbit.zoom, shown.zoom);
        assert_eq!(view.orbit.pan, pivot);
        assert!(view.frame.as_ref().unwrap().orbit == view.orbit);
    });
    app.quit();
    Ok(())
}

fn click_during_render(
    window: &mut VisualTestContext,
    panel: &Entity<Inspector>,
    zoom: f32,
) -> Orbit {
    window.update(|window, cx| {
        panel.update(cx, |view, cx| {
            view.orbit.pitch += 0.2;
            view.orbit.zoom = zoom;
            view.redraw(cx);
            let start = view.preview.get().center();
            view.start(&down(start), window, cx);
            assert_eq!(view.drag.unwrap().orbit.zoom, zoom);
            view.end_drag(cx);
            view.orbit
        })
    })
}

#[test]
fn a_click_resumes_a_suspended_draw_and_never_rolls_back_wheel_zoom() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = orbit_window(&app)?;
    for zoom in [1.35, 2.] {
        let next = click_during_render(&mut window, &panel, zoom);
        draw(&mut window);
        app.read(|cx| assert!(panel.read(cx).frame.as_ref().unwrap().orbit == next));
    }
    app.quit();
    Ok(())
}

#[test]
fn returning_to_a_container_after_panning_does_not_click_it() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.simulate_resize(size(px(420.), px(880.)));
    draw(&mut window);
    window.update(|_, cx| panel.update(cx, |view, cx| view.show_pins(Pins::Containers, cx)));
    draw(&mut window);
    let start = app.read(|cx| panel.read(cx).preview.get().center());
    let modifiers = Modifiers::default();
    window.simulate_mouse_down(start, MouseButton::Left, modifiers);
    window.simulate_mouse_move(start + point(px(35.), px(0.)), MouseButton::Left, modifiers);
    window.simulate_mouse_move(start, MouseButton::Left, modifiers);
    window.simulate_mouse_up(start, MouseButton::Left, modifiers);
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).tab, Tab::Layout));
    window.simulate_click(start, modifiers);
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).tab, Tab::Loot));
    app.quit();
    Ok(())
}
