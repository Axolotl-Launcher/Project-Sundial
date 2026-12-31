// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::{DataRoot, Dimension, Mode, SeedMap, World};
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
    let mut now = Instant::now();
    let start = flight.next(now);
    assert_eq!(start.magnification(), 1.);
    assert_eq!(start.surface_opacity(), 1.);
    assert_eq!(start.camera(eye).at[1], 69.);
    for descending in [true, false] {
        flight.aim(descending, now);
        let mut frames = 0;
        while flight.active() {
            now += Duration::from_millis(16);
            let next = flight.next(now);
            assert!(next.labels() == 0. || next.magnification() == 1.);
            let before = flight.depth().camera(eye);
            let after = next.camera(eye);
            assert!((after.at[1] - before.at[1]).abs() < 5.);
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
    with_underground(false, check_return)
}

fn with_underground(
    reduced: bool,
    check: impl FnOnce(&mut VisualTestContext, gpui::Entity<SeedMap>, gpui::Entity<super::super::Fly>),
) -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())?.into();
    let app = TestAppContext::single();
    let (handle, panel) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        cx.set_reduce_motion(reduced);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| SeedMap::new(window, cx))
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
    check(&mut view, panel, fly);
    app.quit();
    Ok(())
}

fn check_return(
    view: &mut VisualTestContext,
    panel: gpui::Entity<SeedMap>,
    fly: gpui::Entity<super::super::Fly>,
) {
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
    view.update(|_, cx| {
        let lab = panel.read(cx);
        assert!(lab.underground.is_none());
        assert_eq!(lab.camera.center, [42.25, -50.75]);
        assert_eq!(lab.camera.scale, 1.25);
    });
}

#[cfg(debug_assertions)]
#[test]
fn underground_spinner_ends_on_first_image_even_while_streaming() -> gpui::Result<()> {
    with_underground(false, |view, _, fly| {
        view.update(|window, cx| window.draw(cx).clear(cx));
        assert!(view.debug_bounds("underground-loading").is_some());
        fly.update(view, |fly, cx| {
            let scene = fly.scene.take().unwrap();
            let pixels = image::RgbaImage::new(16, 16);
            fly.present((scene, Some(pixels)), fly.depth(), cx);
            assert!(fly.loading.is_some());
        });
        view.update(|window, cx| window.draw(cx).clear(cx));
        assert!(view.debug_bounds("underground-loading").is_none());
    })
}

#[cfg(debug_assertions)]
#[test]
fn underground_spinner_clears_on_failure_with_reduced_motion() -> gpui::Result<()> {
    with_underground(true, |view, _, fly| {
        view.update(|window, cx| window.draw(cx).clear(cx));
        assert!(view.debug_bounds("underground-loading").is_some());
        fly.update(view, |fly, cx| {
            fly.failed = fly.loading.take();
            fly.reveal_failure(cx);
        });
        view.update(|window, cx| window.draw(cx).clear(cx));
        assert!(view.debug_bounds("underground-loading").is_none());
    })
}
