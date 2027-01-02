// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::time::Duration;

const THUMBNAIL_PAIR: &[&str] = &["thumbnail-0", "thumbnail-1"];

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
    wait_for_thumbnails(&mut window, &view, THUMBNAIL_PAIR);
    app.update(crate::enable_standard_balanced_motion);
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

fn open_two_thumbnails(
    app: &TestAppContext,
    view: &Entity<RootView>,
    window: &mut VisualTestContext,
) {
    window.simulate_resize(size(px(720.), px(560.)));
    let directory = first_directory(app, view);
    browser::seed_browser(&directory);
    let photos = directory.join("screenshots");
    std::fs::copy(photos.join("Frame.png"), photos.join("Night.png")).unwrap();
    click(window, "navigate-screenshots");
    wait_for_thumbnails(window, view, THUMBNAIL_PAIR);
}

pub(super) fn wait_for_thumbnails(
    window: &mut VisualTestContext,
    view: &Entity<RootView>,
    selectors: &[&'static str],
) {
    wait_until(
        window,
        "screenshot thumbnails after gallery refresh",
        |window| {
            let checking = window.update(|w, cx| {
                w.draw(cx).clear(cx);
                view.read(cx).instances.checking_directories()
            });
            !checking
                && window.debug_bounds("screenshots.loading").is_none()
                && selectors.iter().all(|id| window.debug_bounds(id).is_some())
        },
    );
}

#[test]
fn screenshot_details_follow_the_pointer_in_reduced_motion_and_expire_in_the_gap() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    open_two_thumbnails(&app, &view, &mut window);
    app.update(|cx| {
        axlauncher_ui::mode::set_motion_preference(cx, axlauncher_mode::MotionPreference::Reduced);
    });
    let draw = |window: &mut VisualTestContext, ms| {
        app.executor().advance_clock(Duration::from_millis(ms));
        window.update(|w, cx| w.draw(cx).clear(cx));
    };
    let first = window.debug_bounds("screenshot:Frame.png").unwrap();
    let next = window.debug_bounds("screenshot:Night.png").unwrap();
    let gap = gpui::point((first.center().x + next.center().x) / 2., first.center().y);
    window.simulate_mouse_move(first.center(), None, Modifiers::default());
    draw(&mut window, 0);
    draw(&mut window, 350);
    assert!(window.debug_bounds("shot-info:Frame.png").is_none());
    draw(&mut window, 250);
    assert!(window.debug_bounds("shot-info:Frame.png").is_some());
    window.simulate_mouse_move(next.center(), None, Modifiers::default());
    draw(&mut window, 0);
    assert!(window.debug_bounds("shot-info:Frame.png").is_none());
    assert!(window.debug_bounds("shot-info:Night.png").is_some());
    window.simulate_mouse_move(gap, None, Modifiers::default());
    draw(&mut window, 0);
    draw(&mut window, 150);
    assert!(window.debug_bounds("shot-info:Night.png").is_none());
    window.simulate_mouse_move(first.center(), None, Modifiers::default());
    draw(&mut window, 0);
    draw(&mut window, 350);
    assert!(window.debug_bounds("shot-info:Frame.png").is_none());
    app.quit();
}

#[test]
fn screenshot_hover_passes_between_thumbnails_without_another_wait() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    open_two_thumbnails(&app, &view, &mut window);
    app.update(crate::enable_standard_balanced_motion);
    let sample = |window: &mut VisualTestContext, ms| {
        app.executor().advance_clock(Duration::from_millis(ms));
        wait_until(window, "hover thumbnails after decode", |window| {
            window.update(|w, cx| w.draw(cx).clear(cx));
            THUMBNAIL_PAIR
                .iter()
                .all(|key| window.debug_bounds(key).is_some())
        });
        ["thumbnail-0", "thumbnail-1"].map(|key| window.debug_bounds(key).unwrap())
    };
    let [first, second] = sample(&mut window, 0);
    let outside = window.debug_bounds("page-title").unwrap().center();
    let gap = gpui::point(second.left() - px(1.), first.center().y);
    window.simulate_mouse_move(second.center(), None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 350), [first, second]);
    window.simulate_mouse_move(first.center(), None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 350), [first, second]);
    let [expanded, _] = sample(&mut window, 450);
    assert!(expanded.size.width > first.size.width);
    window.simulate_mouse_move(gap, None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 40), [expanded, second]);
    window.simulate_mouse_move(second.center(), None, Modifiers::default());
    sample(&mut window, 0);
    let [leaving, entering] = sample(&mut window, 70);
    assert!(first.size.width < leaving.size.width && leaving.size.width < expanded.size.width);
    assert!(second.size.width < entering.size.width && entering.size.width < expanded.size.width);
    let [rest, enlarged] = sample(&mut window, 180);
    assert_eq!(rest, first);
    assert!(enlarged.size.width > entering.size.width);
    window.simulate_mouse_move(first.center(), None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 250), [expanded, second]);
    window.simulate_mouse_move(outside, None, Modifiers::default());
    sample(&mut window, 0);
    window.simulate_mouse_move(second.center(), None, Modifiers::default());
    sample(&mut window, 0);
    assert_eq!(sample(&mut window, 350), [first, second]);
    app.quit();
}

#[test]
fn screenshot_caption_slides_and_reverses_while_images_zoom_in_place() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    open_two_thumbnails(&app, &view, &mut window);
    click(&mut window, "screenshots-sort");
    window.simulate_keystrokes("end enter");
    app.update(crate::enable_standard_balanced_motion);
    wait_for_thumbnails(&mut window, &view, THUMBNAIL_PAIR);
    let draw = |window: &mut VisualTestContext, ms| {
        app.executor().advance_clock(Duration::from_millis(ms));
        window.update(|w, cx| w.draw(cx).clear(cx));
    };
    let first = window.debug_bounds("thumbnail-0").unwrap().center();
    let second = window.debug_bounds("thumbnail-1").unwrap().center();
    window.simulate_mouse_move(first, None, Modifiers::default());
    draw(&mut window, 0);
    draw(&mut window, 800);
    let start = window.debug_bounds("caption:Frame.png").unwrap();
    window.simulate_mouse_move(second, None, Modifiers::default());
    draw(&mut window, 0);
    assert_eq!(window.debug_bounds("caption:Night.png"), Some(start));
    draw(&mut window, 60);
    assert!(window.debug_bounds("caption:Frame.png").is_none());
    let middle = window.debug_bounds("caption:Night.png").unwrap();
    assert_eq!(middle.size, start.size);
    assert!(first.x < middle.center().x && middle.center().x < second.x);
    let image = window.debug_bounds("thumbnail-1").unwrap();
    let previous = window.debug_bounds("thumbnail-0").unwrap();
    assert!((image.center().x - second.x).abs() <= px(0.5));
    assert!((previous.center().x - first.x).abs() <= px(0.5));
    assert!(image.bottom() <= middle.top() + px(1.));
    window.simulate_mouse_move(first, None, Modifiers::default());
    draw(&mut window, 0);
    let reversed = window.debug_bounds("caption:Frame.png").unwrap();
    assert_eq!(reversed.size, middle.size);
    assert!((reversed.left() - middle.left()).abs() <= px(0.5));
    assert!((reversed.top() - middle.top()).abs() <= px(0.5));
    assert!(window.debug_bounds("caption:Night.png").is_none());
    draw(&mut window, 30);
    let returning = window.debug_bounds("caption:Frame.png").unwrap();
    assert!(start.left() < returning.left() && returning.left() < middle.left());
    window.simulate_click(first, Modifiers::default());
    wait_for(&mut window, "shot-preview-0");
    app.quit();
}

#[test]
fn screenshot_thumbnail_grows_only_after_lingering_and_settles_on_exit() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    open_two_thumbnails(&app, &view, &mut window);
    app.update(crate::enable_standard_balanced_motion);
    let sample = |window: &mut VisualTestContext, ms| {
        app.executor().advance_clock(Duration::from_millis(ms));
        wait_until(window, "hover thumbnail after decode", |window| {
            window.update(|w, cx| w.draw(cx).clear(cx));
            window.debug_bounds("thumbnail-0").is_some()
        });
        window.debug_bounds("thumbnail-0").unwrap()
    };
    let outside = window.debug_bounds("page-title").unwrap().center();
    window.simulate_mouse_move(outside, None, Modifiers::default());
    let first = sample(&mut window, 0);
    wait_for(&mut window, "thumbnail-1");
    let next = window.debug_bounds("thumbnail-1").unwrap();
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
    wait_for(&mut window, "thumbnail-1");
    assert_eq!(window.debug_bounds("thumbnail-1").unwrap(), next);
    window.simulate_mouse_move(outside, None, Modifiers::default());
    sample(&mut window, 0);
    let leaving = sample(&mut window, 50);
    assert!(first.size.width < leaving.size.width && leaving.size.width < enlarged.size.width);
    assert_eq!(sample(&mut window, 160), first);
    app.update(|cx| {
        axlauncher_ui::mode::set_motion_preference(cx, axlauncher_mode::MotionPreference::Reduced);
    });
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
    wait_for_thumbnails(&mut window, &view, &["thumbnail-3"]);
    app.update(crate::enable_standard_balanced_motion);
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
