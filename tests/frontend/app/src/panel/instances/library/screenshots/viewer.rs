// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use gpui::{MouseButton, ScrollDelta, ScrollEvent, point};

fn image_bounds(window: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    window.update(|w, cx| w.draw(cx).clear(cx));
    window.debug_bounds("preview-image").unwrap()
}

#[test]
fn screenshot_preview_supports_zoom_drag_fit_and_copy_at_compact_width() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(560.)));
    browser::seed_browser(&first_directory(&app, &view));
    click(&mut window, "navigate-screenshots");
    click(&mut window, "screenshot:Frame.png");
    wait_for(&mut window, "instance-shot-preview");
    let fitted = image_bounds(&mut window);
    let stage = window.debug_bounds("instance-shot-preview").unwrap();
    assert!(fitted.size.height > px(100.) && fitted.size.height <= stage.size.height);
    let last = window.debug_bounds("screenshot-recycle").unwrap();
    assert!(last.right() <= stage.right() && last.bottom() <= px(560.));
    click(&mut window, "screenshots.zoom-in");
    let zoomed = image_bounds(&mut window);
    assert!(zoomed.size.height > fitted.size.height);
    let center = stage.center();
    window.simulate_mouse_move(center, None, Modifiers::default());
    window.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Lines(point(0., 2.)),
        ..Default::default()
    });
    let larger = image_bounds(&mut window);
    assert!(larger.size.height > zoomed.size.height);
    let drag = center + point(px(0.), px(24.));
    window.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(
        center + point(px(0.), px(8.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    window.simulate_mouse_move(drag, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_up(drag, MouseButton::Left, Modifiers::default());
    assert!(image_bounds(&mut window).top() > larger.top());
    click(&mut window, "screenshots.fit");
    assert_eq!(image_bounds(&mut window), fitted);
    click(&mut window, "screenshots.zoom-out");
    assert!(image_bounds(&mut window).size.width < fitted.size.width);
    verify_image_copy(&app, &mut window);
    window.simulate_keystrokes("escape");
    wait_for(&mut window, "screenshot:Frame.png");
    assert!(window.debug_bounds("instance-shot-preview").is_none());
    app.quit();
}

#[test]
fn screenshot_arrows_slide_the_image_in_both_directions_and_reset_zoom() {
    use std::time::Duration;
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(800.)));
    let directory = first_directory(&app, &view);
    browser::seed_browser(&directory);
    let photos = directory.join("screenshots");
    std::fs::copy(photos.join("Frame.png"), photos.join("Night.png")).unwrap();
    click(&mut window, "navigate-screenshots");
    wait_for(&mut window, "screenshot:Night.png");
    click(&mut window, "screenshots-sort");
    window.simulate_keystrokes("end enter");
    click(&mut window, "screenshot:Frame.png");
    wait_for(&mut window, "shot-preview-0");
    let fitted = image_bounds(&mut window);
    click(&mut window, "screenshots.zoom-in");
    assert!(image_bounds(&mut window).size.height > fitted.size.height);
    app.update(crate::enable_standard_balanced_motion);
    window.simulate_keystrokes("right");
    wait_for(&mut window, "shot-preview-1");
    let start = image_bounds(&mut window);
    assert!(start.left() > fitted.left());
    app.executor().advance_clock(Duration::from_millis(70));
    let midway = image_bounds(&mut window);
    assert!(midway.left() < start.left() && midway.left() > fitted.left());
    app.executor().advance_clock(Duration::from_millis(300));
    assert_eq!(image_bounds(&mut window), fitted);
    click(&mut window, "screenshots.previous");
    wait_for(&mut window, "shot-preview-0");
    assert!(image_bounds(&mut window).left() < fitted.left());
    app.executor().advance_clock(Duration::from_millis(300));
    assert_eq!(image_bounds(&mut window), fitted);
    app.update(|cx| {
        axlauncher_ui::mode::set_motion_preference(cx, axlauncher_mode::MotionPreference::Reduced);
    });
    click(&mut window, "screenshots.next");
    wait_for(&mut window, "shot-preview-1");
    assert_eq!(image_bounds(&mut window), fitted);
    app.quit();
}

#[test]
fn screenshot_gallery_releases_thumbnails_and_recovers_from_oversized_replacements() {
    use crate::panel::instances::{
        library::screenshot_images::Thumbnails, screenshots::PreviewFrame,
    };

    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    let directory = first_directory(&app, &view).join("screenshots");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("Frame.png");
    image::RgbaImage::new(8193, 1).save(&path).unwrap();
    click(&mut window, "navigate-screenshots");
    wait_for(&mut window, "thumbnail-broken-0");
    click(&mut window, "screenshot:Frame.png");
    wait_for(&mut window, "screenshot-broken");
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    let thumbnails = std::rc::Rc::new(std::cell::RefCell::new(None));
    let observed = thumbnails.clone();
    let _observer = app.read(|cx| {
        cx.observe_new::<Thumbnails>(move |_, _, cx| {
            observed.replace(Some(cx.weak_entity()));
        })
    });
    image::RgbaImage::new(50, 30).save(&path).unwrap();
    click(&mut window, "screenshots-refresh");
    wait_for(&mut window, "thumbnail-0");
    let cache = thumbnails.take().unwrap();
    let thumbnail = app.read(|cx| cache.upgrade().unwrap().read(cx).frame(0));
    assert!(thumbnail.upgrade().is_some());
    click(&mut window, "screenshot:Frame.png");
    wait_for(&mut window, "instance-shot-preview");
    let preview = app.read(|cx| cx.global::<PreviewFrame>().0.clone());
    assert!(preview.upgrade().is_some());
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    assert!(preview.upgrade().is_none());
    assert!(thumbnail.upgrade().is_some());
    return_to_library(&mut window, &view);
    assert!(thumbnail.upgrade().is_none());
    app.quit();
}
