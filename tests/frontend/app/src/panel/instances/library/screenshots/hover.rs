// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::time::Duration;

#[test]
fn screenshot_caption_animates_in_and_out_on_hover() {
    use axlauncher_ui::motion::{ENTER_DURATION, EXIT_DURATION};
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    let directory = first_directory(&app, &view);
    super::browser::seed_browser(&directory);
    let photos = directory.join("screenshots");
    std::fs::copy(photos.join("Frame.png"), photos.join("Night.png")).unwrap();
    click(&mut window, "navigate-screenshots");
    wait_for(&mut window, "screenshot:Frame.png");
    app.update(|cx| cx.set_reduce_motion(false));
    let card = window.debug_bounds("screenshot:Frame.png").unwrap();
    let outside = window.debug_bounds("page-title").unwrap().center();
    let sample = |window: &mut VisualTestContext| {
        window.update(|w, cx| w.draw(cx).clear(cx));
        window.debug_bounds("caption:Frame.png")
    };
    window.simulate_mouse_move(card.center(), None, Modifiers::default());
    sample(&mut window);
    app.executor().advance_clock(ENTER_DURATION / 4);
    let entering = sample(&mut window).unwrap();
    assert!(window.debug_bounds("caption:Night.png").is_none());
    app.executor().advance_clock(ENTER_DURATION);
    let visible = sample(&mut window).unwrap();
    assert!(entering.top() > visible.top());
    window.simulate_mouse_move(outside, None, Modifiers::default());
    sample(&mut window);
    app.executor().advance_clock(EXIT_DURATION / 2);
    assert!(sample(&mut window).unwrap().top() > visible.top());
    app.executor().advance_clock(EXIT_DURATION);
    assert!(sample(&mut window).is_none());
    app.quit();
}

#[test]
fn screenshot_thumbnail_grows_only_after_lingering_and_settles_on_exit() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(560.)));
    let directory = first_directory(&app, &view);
    browser::seed_browser(&directory);
    let photos = directory.join("screenshots");
    std::fs::copy(photos.join("Frame.png"), photos.join("Night.png")).unwrap();
    click(&mut window, "navigate-screenshots");
    wait_for(&mut window, "thumbnail-0");
    wait_for(&mut window, "thumbnail-1");
    app.update(|cx| cx.set_reduce_motion(false));
    let sample = |window: &mut VisualTestContext, ms| {
        app.executor().advance_clock(Duration::from_millis(ms));
        window.update(|w, cx| w.draw(cx).clear(cx));
        window.debug_bounds("thumbnail-0").unwrap()
    };
    let first = sample(&mut window, 0);
    let next = window.debug_bounds("thumbnail-1").unwrap();
    let outside = window.debug_bounds("page-title").unwrap().center();
    window.simulate_mouse_move(first.center(), None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 400), first);
    window.simulate_mouse_move(outside, None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 300), first);
    window.simulate_mouse_move(first.center(), None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 400), first);
    let entering = sample(&mut window, 160);
    let enlarged = sample(&mut window, 220);
    assert!(first.size.width < entering.size.width && entering.size.width < enlarged.size.width);
    assert!(enlarged.top() < first.top() && enlarged.bottom() > first.bottom());
    assert!(enlarged.left() < first.left() && enlarged.right() < next.left());
    assert_eq!(window.debug_bounds("thumbnail-1").unwrap(), next);
    window.simulate_mouse_move(outside, None, Modifiers::default());
    sample(&mut window, 0);
    let leaving = sample(&mut window, 50);
    assert!(first.size.width < leaving.size.width && leaving.size.width < enlarged.size.width);
    assert_eq!(sample(&mut window, 160), first);
    app.update(|cx| cx.set_reduce_motion(true));
    window.simulate_mouse_move(first.center(), None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 800), first);
    window.simulate_mouse_down(
        first.center(),
        gpui::MouseButton::Left,
        Modifiers::default(),
    );
    window.simulate_mouse_move(next.center(), gpui::MouseButton::Left, Modifiers::default());
    window.simulate_mouse_up(next.center(), gpui::MouseButton::Left, Modifiers::default());
    sample(&mut window, 0);
    assert!(window.debug_bounds("screenshots-selected-2").is_some());
    app.quit();
}

#[test]
fn screenshot_hover_details_fit_below_the_image_and_open_the_right_preview() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(560.)));
    let directory = first_directory(&app, &view);
    browser::seed_browser(&directory);
    let photos = directory.join("screenshots");
    for name in ["A.png", "B.png", "C.png"] {
        std::fs::copy(photos.join("Frame.png"), photos.join(name)).unwrap();
    }
    click(&mut window, "navigate-screenshots");
    click(&mut window, "screenshots-sort");
    window.simulate_keystrokes("end enter");
    wait_for(&mut window, "thumbnail-3");
    app.update(|cx| cx.set_reduce_motion(false));
    let draw = |window: &mut VisualTestContext, ms| {
        app.executor().advance_clock(Duration::from_millis(ms));
        window.update(|w, cx| w.draw(cx).clear(cx));
    };
    let initial = window.debug_bounds("thumbnail-3").unwrap();
    let target = initial.center();
    window.simulate_mouse_move(target, None, Modifiers::default());
    draw(&mut window, 0);
    draw(&mut window, 300);
    let compact = window.debug_bounds("caption:Frame.png").unwrap();
    assert!(compact.top() < initial.bottom());
    assert!(window.debug_bounds("shot-info:Frame.png").is_none());
    draw(&mut window, 550);
    let image = window.debug_bounds("thumbnail-3").unwrap();
    let caption = window.debug_bounds("caption:Frame.png").unwrap();
    let info = window.debug_bounds("shot-info:Frame.png").unwrap();
    assert!(image.size.width > initial.size.width);
    assert!(image.bottom() <= caption.top() + px(1.));
    assert!(caption.bottom() <= px(560.) && caption.contains(&info.center()));
    assert!(caption.size.height > compact.size.height);
    window.simulate_mouse_move(info.center(), None, Modifiers::default());
    draw(&mut window, 300);
    assert_eq!(window.debug_bounds("shot-info:Frame.png"), Some(info));
    window.simulate_click(info.center(), Modifiers::default());
    wait_for(&mut window, "shot-preview-3");
    assert!(window.debug_bounds("shot-info:Frame.png").is_none());
    app.quit();
}
