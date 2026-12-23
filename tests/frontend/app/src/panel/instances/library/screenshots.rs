// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "screenshots/grouping.rs"]
mod grouping;
#[path = "screenshots/viewer.rs"]
mod viewer;

#[test]
fn empty_screenshots_page_centers_the_hint_without_filters() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, _, mut window) = library_window(root.path(), &lifecycle);
    click(&mut window, "navigate-screenshots");
    wait_for(&mut window, "screenshots.empty");
    for (width, height) in [(720., 560.), (1280., 900.)] {
        window.simulate_resize(size(px(width), px(height)));
        window.update(|w, cx| w.draw(cx).clear(cx));
        let page = window.debug_bounds("screenshots-page").unwrap();
        let empty = window.debug_bounds("screenshots.empty").unwrap();
        assert!((page.center().x - empty.center().x).abs() <= px(1.));
        assert!((page.center().y - empty.center().y).abs() <= px(1.));
        assert!(window.debug_bounds("screenshots.search").is_none());
    }
    app.quit();
}

#[test]
fn screenshots_refresh_search_and_preview_real_files() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(560.)));
    click(&mut window, "navigate-screenshots");
    wait_for(&mut window, "screenshots.empty");
    let directory = app.read(|cx| {
        let root = view.read(cx);
        assert_eq!(root.page, Page::Screenshots);
        root.instances
            .entries()
            .find(|e| e.name() == "Alpha")
            .unwrap()
            .location()
            .working_directory()
            .to_owned()
    });
    super::browser::seed_browser(&directory);
    let photos = directory.join("screenshots");
    for file in ["Dawn.png", "Night.png"] {
        std::fs::copy(photos.join("Frame.png"), photos.join(file)).unwrap();
    }
    click(&mut window, "screenshots-refresh");
    wait_for(&mut window, "screenshot:Frame.png");
    verify_compact_languages(&mut window);
    verify_grid_columns(&mut window);
    verify_busy_viewer(&app, &mut window);
    verify_selection(&app, &mut window);
    verify_groups(&mut window);
    click(&mut window, "screenshots.search");
    window.simulate_keystrokes("d a w n");
    wait_for(&mut window, "screenshot:Dawn.png");
    window.simulate_keystrokes("ctrl-a");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshots-clear").is_none());
    assert!(window.debug_bounds("screenshot:Frame.png").is_none());
    verify_preview(&app, &mut window);
    app.read(|cx| assert_eq!(view.read(cx).instances.selected().unwrap().name(), "Alpha"));
    click(&mut window, "navigate-instances");
    wait_for(&mut window, "tile-cover:Alpha");
    app.quit();
}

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
    use std::time::Duration;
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
    app.quit();
}

fn verify_grid_columns(window: &mut VisualTestContext) {
    for (width, columns) in [(720., 2), (1080., 3)] {
        window.simulate_resize(size(px(width), px(820.)));
        window.update(|w, cx| w.draw(cx).clear(cx));
        let first = [
            "screenshot:Frame.png",
            "screenshot:Dawn.png",
            "screenshot:Night.png",
        ]
        .map(|key| window.debug_bounds(key).unwrap());
        let top = first
            .iter()
            .map(|bounds| bounds.top())
            .reduce(|a, b| a.min(b))
            .unwrap();
        assert_eq!(first.iter().filter(|b| b.top() == top).count(), columns);
        let search = window.debug_bounds("screenshots.search").unwrap();
        assert!(search.size.width > px(100.) && search.right() < px(width));
    }
}

fn verify_preview(app: &TestAppContext, window: &mut VisualTestContext) {
    click(window, "screenshot:Dawn.png");
    wait_for(window, "instance-shot-preview");
    for id in [
        "screenshots.previous",
        "screenshots.next",
        "reveal-shot",
        "screenshot-recycle",
    ] {
        let bounds = window.debug_bounds(id).unwrap();
        assert_eq!(bounds.size.width, bounds.size.height, "{id}");
        assert!(bounds.size.width >= px(32.), "{id}");
    }
    verify_image_copy(app, window);
    window.simulate_keystrokes("escape");
    click(window, "screenshot:Dawn.png");
    wait_for(window, "instance-shot-preview");
    click(window, "screenshot-instance");
    wait_for(window, "instance-detail-header");
}

fn verify_groups(window: &mut VisualTestContext) {
    click(window, "screenshots-select-section-0");
    wait_for(window, "screenshots-selected-3");
    click(window, "screenshots-select-section-0");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshots-clear").is_none());
    click(window, "screenshots-select-section-0");
    click(window, "screenshots-day-today");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshot:Frame.png").is_none());
    click(window, "screenshots-grouping");
    window.simulate_keystrokes("end enter");
    wait_for(window, "screenshot:Frame.png");
    assert!(window.debug_bounds("screenshots-day-today").is_none());
    click(window, "screenshots-grouping");
    window.simulate_keystrokes("home enter");
    click(window, "screenshots-day-today");
    wait_for(window, "screenshot:Frame.png");
}

fn verify_selection(app: &TestAppContext, window: &mut VisualTestContext) {
    let mut cards = [
        "screenshot:Dawn.png",
        "screenshot:Frame.png",
        "screenshot:Night.png",
    ]
    .map(|name| window.debug_bounds(name).unwrap().center());
    cards.sort_by(|a, b| f32::from(a.x).total_cmp(&f32::from(b.x)));
    window.simulate_mouse_down(cards[0], gpui::MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(cards[1], gpui::MouseButton::Left, Modifiers::default());
    window.simulate_mouse_up(cards[1], gpui::MouseButton::Left, Modifiers::default());
    wait_for(window, "screenshots-selected-2");
    window.simulate_keystrokes("ctrl-a");
    wait_for(window, "screenshots-selected-3");
    window.simulate_keystrokes("escape");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshots-clear").is_none());
    window.simulate_click(
        cards[0],
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
    );
    wait_for(window, "screenshots-selected-1");
    window.simulate_click(
        cards[2],
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    wait_for(window, "screenshots-selected-3");
    let toggle = window.debug_bounds("screenshot-toggle-1").unwrap();
    assert_eq!(toggle.size.width, toggle.size.height);
    assert!(toggle.size.width >= px(32.));
    click(window, "screenshot-toggle-1");
    wait_for(window, "screenshots-selected-2");
    click(window, "screenshots-all");
    wait_for(window, "screenshots-selected-3");
    verify_batch(app, window);
    wait_for(window, "screenshots.exported");
    click(window, "screenshots-clear");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshots-clear").is_none());
}

fn verify_batch(app: &TestAppContext, window: &mut VisualTestContext) {
    click(window, "screenshots-delete");
    cancel_recycle(window);
    wait_for(window, "screenshots-selected-3");
    click(window, "screenshots-export");
    assert!(app.did_prompt_for_new_path());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shots.zip");
    app.simulate_new_path_selection(|_| Some(path.clone()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !path.exists() {
        window.run_until_parked();
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    assert_eq!(archive.len(), 3);
    for name in ["Frame.png", "Dawn.png", "Night.png"] {
        assert!(
            archive
                .file_names()
                .any(|entry| entry.is_ok_and(|entry| entry.ends_with(name)))
        );
    }
}

fn verify_image_copy(app: &TestAppContext, window: &mut VisualTestContext) {
    click(window, "screenshot-copy");
    app.read(|cx| {
        assert!(matches!(
            cx.read_from_clipboard().unwrap().entries(),
            [gpui::ClipboardEntry::Image(_)]
        ))
    });
}

fn verify_compact_languages(window: &mut VisualTestContext) {
    use axlauncher_core::desktop::settings::LauncherLanguage;
    for language in [
        LauncherLanguage::TraditionalChinese,
        LauncherLanguage::SimplifiedChinese,
        LauncherLanguage::English,
    ] {
        window.update(|w, cx| {
            crate::i18n::set_language(language, cx);
            w.draw(cx).clear(cx);
        });
        let title = window.debug_bounds("page-title").unwrap();
        let grouping = window.debug_bounds("screenshots-grouping").unwrap();
        let refresh = window.debug_bounds("screenshots-refresh").unwrap();
        let search = window.debug_bounds("screenshots.search").unwrap();
        assert!(refresh.left() > title.right() && grouping.right() <= search.left());
        assert!(refresh.right() <= px(720.) && search.size.width > px(100.));
    }
}

fn first_directory(app: &TestAppContext, view: &Entity<RootView>) -> std::path::PathBuf {
    app.read(|cx| {
        view.read(cx)
            .instances
            .entries()
            .next()
            .unwrap()
            .location()
            .working_directory()
            .to_owned()
    })
}

fn verify_busy_viewer(app: &TestAppContext, window: &mut VisualTestContext) {
    click(window, "screenshots-select-section-0");
    click(window, "screenshots-export");
    assert!(app.did_prompt_for_new_path());
    click(window, "screenshots-clear");
    click(window, "screenshot:Frame.png");
    wait_for(window, "instance-shot-preview");
    click(window, "screenshot-recycle");
    wait_for(window, "instance-shot-preview");
    app.simulate_new_path_selection(|_| None);
    window.run_until_parked();
    click(window, "screenshot-recycle");
    cancel_recycle(window);
}

fn cancel_recycle(window: &mut VisualTestContext) {
    window.run_until_parked();
    let cancel = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|node| {
                node.path().last()
                    == Some(&axlauncher_ui::ElementId::from("quiet-confirmation-cancel"))
            })
            .unwrap()
            .bounds()
    });
    window.simulate_click(cancel.center(), Modifiers::default());
}
