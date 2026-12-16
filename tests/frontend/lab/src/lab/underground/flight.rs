// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::lab::{DataRoot, Dimension, Lab, Mode, World};
use axlauncher_ui::{AppContext, WindowOptions, kit};
use gpui::{TestAppContext, VisualTestContext};
use std::time::Duration;

#[test]
fn descent_and_ascent_share_the_same_camera_path() {
    let eye = Camera {
        at: [-12.5, 17., 8.5],
        yaw: 1.3,
        pitch: 0.4,
    };
    let mut flight = Flight::new(false);
    let mut now = flight.started;
    let start = flight.next(now);
    assert_eq!(flight.surface(now).0.magnification(), 1.);
    assert_eq!(start.surface_opacity(), 1.);
    assert_eq!(start.camera(eye).at[1], 69.);
    for descending in [true, false] {
        flight.aim(descending, now);
        let mut frames = 0;
        while flight.active() {
            now += Duration::from_millis(16);
            let next = flight.next(now);
            let before = flight.depth().camera(eye);
            let after = next.camera(eye);
            assert!((after.at[1] - before.at[1]).abs() < 7.);
            assert!(flight.present(next, false));
            frames += 1;
            assert!(frames < 45);
        }
        if descending {
            assert_eq!(flight.depth().camera(eye), eye);
        }
    }
    assert!(flight.at_surface());
    assert_eq!(flight.depth().camera(eye), start.camera(eye));
}

#[test]
fn surface_moves_immediately_and_waits_for_the_first_frame_before_fading() {
    let mut flight = Flight::new(false);
    let (early, moving) = flight.surface(flight.started + Duration::from_millis(32));
    assert!(moving);
    assert!(early.magnification() > 1.);
    assert!(early.labels() < 1.);
    let later = flight.started + Duration::from_secs(2);
    let (waiting, moving) = flight.surface(later);
    assert!(!moving);
    assert!(flight.at_surface());
    assert_eq!(waiting.opacity, 1.);
    let first = flight.next(later);
    assert!(flight.present(first, false));
    assert_eq!(
        flight.surface(later).0.magnification(),
        waiting.magnification()
    );
    let next = flight.next(later + Duration::from_millis(16));
    assert!(next.surface_opacity() < 1.);
    assert!(!Flight::new(true).surface(later).1);
}

#[test]
fn zoom_keeps_moving_across_delayed_frames_and_reverses_without_jumping() {
    let mut flight = Flight::new(false);
    let mut now = flight.started;
    let mut previous = 1.;
    for index in 1..=40 {
        now += Duration::from_millis(16);
        let (surface, moving) = flight.surface(now);
        assert!(moving);
        assert!(surface.magnification() > previous);
        previous = surface.magnification();
        if index <= 20 {
            assert_eq!(surface.opacity, 1.);
        }
        if index == 20 || index == 28 {
            let frame = flight.next(now);
            assert!(flight.present(frame, false));
            assert_eq!(flight.surface(now).0.magnification(), previous);
        }
    }
    assert!(flight.surface(now).0.opacity < 1.);
    flight.aim(false, now);
    assert_eq!(flight.surface(now).0.magnification(), previous);
    let frame = flight.next(now + Duration::from_millis(16));
    assert!(flight.present(frame, false));
    assert!(flight.surface(now).0.magnification() < previous);
}

#[test]
fn mid_flight_reversal_ignores_a_late_frame_and_reduced_motion_snaps() {
    let mut flight = Flight::new(false);
    let now = Instant::now();
    flight.aim(false, now);
    flight.present(Depth(0.6), false);
    assert!(flight.at_surface());
    flight.aim(true, now);
    assert!(flight.present(Depth(0.45), false));
    flight.aim(false, now);
    assert!(!flight.present(Depth(0.55), false));
    assert_eq!(flight.depth().0, 0.45);
    assert!(flight.present(Depth(0.4), true));
    assert!(flight.at_surface());
    assert!(!Flight::new(true).active());
}

#[test]
fn the_map_keeps_its_zoom_and_center_until_the_return_flight_finishes() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())?.into();
    let app = TestAppContext::single();
    let (handle, panel) = app.update(|cx| {
        kit::init(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| Lab::new(window, cx))
        })
    })?;
    let mut view = VisualTestContext::from_window(handle, &app);
    view.run_until_parked();
    let fly = view.update(|window, cx| {
        panel.update(cx, |lab, cx| {
            lab.root = Some(root);
            lab.world = Some(World::new("1", "1.21.3", Dimension::Overworld, 64).unwrap());
            lab.camera.center = [42.25, -50.75];
            lab.camera.scale = 1.25;
            lab.mode = Mode::Underground;
            lab.sync_underground(window, cx);
            let fly = lab.underground.clone().unwrap();
            fly.update(cx, |fly, _| fly.loading = Some([0, 0]));
            cx.notify();
            fly
        })
    });
    view.run_until_parked();
    view.update(|window, cx| {
        fly.update(cx, |fly, cx| {
            assert!(fly.flight.at_surface());
            fly.ready = true;
            fly.scene = None;
            fly.flight.present(Depth(0.5), false);
            cx.emit(super::super::FrameChanged);
        });
        window.draw(cx).clear(cx);
    });
    view.update(|window, cx| {
        panel.update(cx, |lab, cx| {
            lab.set_mode(Mode::Structures, window, cx);
        })
    });
    view.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(panel.read(cx).underground.is_some());
        fly.update(cx, |fly, cx| {
            fly.flight.present(Depth(0.), false);
            cx.emit(super::super::FrameChanged);
        });
        window.draw(cx).clear(cx);
    });
    view.run_until_parked();
    app.read(|cx| {
        let lab = panel.read(cx);
        assert!(lab.underground.is_none());
        assert_eq!(lab.camera.center, [42.25, -50.75]);
        assert_eq!(lab.camera.scale, 1.25);
    });
    app.quit();
    Ok(())
}
