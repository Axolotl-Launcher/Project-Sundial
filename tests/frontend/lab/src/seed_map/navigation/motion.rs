// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::map_window;
use super::*;
use axlauncher_ui::{Bounds, Modifiers, MouseButton, ScrollDelta, ScrollEvent, point, px, size};
use gpui::{TestAppContext, VisualTestContext};

fn scroll(window: &mut VisualTestContext, position: Point<Pixels>, delta: ScrollDelta) {
    window.simulate_event(ScrollEvent {
        position,
        delta,
        ..Default::default()
    });
}

fn draw(window: &mut VisualTestContext, app: &TestAppContext, elapsed: Duration) {
    app.executor().advance_clock(elapsed);
    window.update(|window, cx| window.draw(cx).clear(cx));
}

#[test]
fn zoom_timing_and_world_anchor_do_not_depend_on_frame_count() {
    let camera = Camera {
        center: [-29_900_000.25, 102.75],
        bounds: Bounds::new(point(px(80.), px(140.)), size(px(980.), px(620.))),
        ..Default::default()
    };
    let anchor = point(px(234.), px(421.));
    let before = camera.world(anchor);
    let started = Instant::now();
    let motion = Motion {
        started,
        movement: Movement::Zoom {
            anchor,
            from: camera.scale,
            to: 0.25,
        },
    };
    let mut midpoint = None;
    for frames in [2, 10, 30, 150] {
        let mut view = camera;
        let mut sample = |step| {
            let now = started + WHEEL_DURATION * step / frames;
            let done = motion.advance(&mut view, now, false);
            assert_eq!(done, step == frames);
            let after = view.world(anchor);
            assert!((before[0] - after[0]).abs() < 1e-6);
            assert!((before[1] - after[1]).abs() < 1e-6);
            view.scale
        };
        let steps = (1..=frames).map(&mut sample).collect::<Vec<_>>();
        let half = steps[frames as usize / 2 - 1];
        assert!(half > 0.25 && half < 1.);
        assert_eq!(*midpoint.get_or_insert(half), half);
        assert_eq!(view.scale, 0.25);
    }
}

#[test]
fn wheel_accumulates_reverses_and_yields_to_a_touchpad() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, false)?;
    let camera = |window: &mut VisualTestContext| window.update(|_, cx| panel.read(cx).camera);
    let anchor = camera(&mut window).bounds.center() - point(px(43.), px(21.));
    let world = camera(&mut window).world(anchor);
    let step = ScrollDelta::Lines(point(0., 3.));
    scroll(&mut window, anchor, step);
    scroll(&mut window, anchor, step);
    draw(&mut window, &app, WHEEL_DURATION);
    let end = 4. / 4_f64.powf(1. / 3.);
    assert!((camera(&mut window).scale - end).abs() < 1e-8);
    scroll(&mut window, anchor, step);
    draw(&mut window, &app, WHEEL_DURATION / 5);
    let part = camera(&mut window).scale;
    assert!(part < end && part > 2.);
    scroll(&mut window, anchor, ScrollDelta::Lines(point(0., -1.)));
    draw(&mut window, &app, WHEEL_DURATION / 6);
    let reversed = camera(&mut window).scale;
    assert!(reversed > part);
    scroll(
        &mut window,
        anchor,
        ScrollDelta::Pixels(point(px(0.), px(5.))),
    );
    let direct = camera(&mut window);
    assert!(direct.scale < reversed);
    draw(&mut window, &app, WHEEL_DURATION);
    assert_eq!(camera(&mut window).scale, direct.scale);
    let at = direct.world(anchor);
    assert!((at[0] - world[0]).abs() < 1e-6 && (at[1] - world[1]).abs() < 1e-6);
    app.quit();
    Ok(())
}

#[test]
fn dragging_cancels_a_pan_at_the_visible_center_without_changing_zoom() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, false)?;
    window.update(|window, cx| {
        panel.update(cx, |map, cx| map.center_on([200, -50], window, cx));
    });
    draw(&mut window, &app, SWAP_DURATION / 4);
    let camera = window.update(|_, cx| panel.read(cx).camera);
    assert!(camera.center[0] > 0. && camera.center[0] < 200.);
    let start = camera.bounds.center();
    let end = start + point(px(24.), px(0.));
    let button = MouseButton::Left;
    let modifiers = Modifiers::default();
    window.simulate_mouse_down(start, button, modifiers);
    window.simulate_mouse_move(end, button, modifiers);
    scroll(
        &mut window,
        end,
        ScrollDelta::Pixels(point(px(0.), px(90.))),
    );
    window.simulate_mouse_up(end, button, modifiers);
    draw(&mut window, &app, SWAP_DURATION);
    window.update(|_, cx| {
        let map = panel.read(cx);
        assert_eq!(map.camera.scale, camera.scale);
        assert_eq!(map.camera.center[0], camera.center[0] - 24. * camera.scale);
        assert_eq!(map.camera.center[1], camera.center[1]);
        assert_eq!(
            map.request(cx).unwrap().1,
            map.camera.center.map(|n| n.round() as i32)
        );
        assert!(map.motion.is_none());
    });
    app.quit();
    Ok(())
}

#[test]
fn distant_jumps_and_reduced_motion_never_wait_for_an_animation() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, false)?;
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            map.center_on([180_000, -90_000], window, cx);
            assert!(map.motion.is_none());
            assert_eq!(map.camera.center, [180_000., -90_000.]);
            map.center_on([180_100, -90_000], window, cx);
            assert!(map.motion.is_some());
        });
        cx.set_reduce_motion(true);
    });
    draw(&mut window, &app, Duration::ZERO);
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            assert_eq!(map.camera.center, [180_100., -90_000.]);
            map.zoom(map.camera.bounds.center(), 2., window, cx);
            assert_eq!(map.camera.scale, 2.);
            map.center_on([180_080, -90_040], window, cx);
            assert_eq!(map.camera.center, [180_080., -90_040.]);
            assert!(map.motion.is_none());
        });
    });
    app.quit();
    Ok(())
}
