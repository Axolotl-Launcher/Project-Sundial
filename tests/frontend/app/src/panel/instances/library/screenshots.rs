// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn screenshot_center_opens_refreshes_searches_and_previews_real_files() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(560.)));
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
    verify_grid_columns(&mut window);
    verify_caption(&app, &mut window);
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

fn verify_caption(app: &TestAppContext, window: &mut VisualTestContext) {
    use axlauncher_ui::motion::{ENTER_DURATION, EXIT_DURATION};
    app.update(|cx| cx.set_reduce_motion(false));
    let card = window.debug_bounds("screenshot:Frame.png").unwrap();
    let outside = window.debug_bounds("page-title").unwrap().center();
    let sample = |window: &mut VisualTestContext| {
        window.update(|w, cx| w.draw(cx).clear(cx));
        window.debug_bounds("caption:Frame.png")
    };
    window.simulate_mouse_move(card.center(), None, Modifiers::default());
    sample(window);
    app.executor().advance_clock(ENTER_DURATION / 4);
    let entering = sample(window).unwrap();
    assert!(window.debug_bounds("caption:Night.png").is_none());
    app.executor().advance_clock(ENTER_DURATION);
    let visible = sample(window).unwrap();
    assert!(entering.top() > visible.top());
    window.simulate_mouse_move(outside, None, Modifiers::default());
    sample(window);
    app.executor().advance_clock(EXIT_DURATION / 2);
    assert!(sample(window).unwrap().top() > visible.top());
    app.executor().advance_clock(EXIT_DURATION);
    assert!(sample(window).is_none());
    app.update(|cx| cx.set_reduce_motion(true));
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
    click(window, "screenshots-select-day-0");
    wait_for(window, "screenshots-selected-3");
    click(window, "screenshots-select-day-0");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshots-clear").is_none());
    click(window, "screenshots-select-day-0");
    click(window, "screenshots-day-today");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshot:Frame.png").is_none());
    click(window, "screenshots-date");
    wait_for(window, "screenshot:Frame.png");
    assert!(window.debug_bounds("screenshots-day-today").is_none());
    click(window, "screenshots-date");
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

#[test]
fn screenshot_center_persists_group_membership_without_moving_files() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(560.)));
    let directory = first_directory(&app, &view);
    super::browser::seed_browser(&directory);
    click(&mut window, "navigate-screenshots");
    wait_for(&mut window, "screenshot:Frame.png");
    let card = window.debug_bounds("screenshot:Frame.png").unwrap();
    window.simulate_click(
        card.center(),
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
    );
    wait_for(&mut window, "screenshots-selected-1");
    click(&mut window, "screenshots-new-group");
    wait_for(&mut window, "screenshots-save-group");
    click(&mut window, "screenshots-save-group");
    wait_for(&mut window, "screenshots.invalid-name");
    window.simulate_keystrokes("d a w n");
    click(&mut window, "screenshots-save-group");
    wait_for(&mut window, "screenshots-delete-group");
    wait_for(&mut window, "screenshot:Frame.png");
    click(&mut window, "screenshots-new-group");
    wait_for(&mut window, "screenshots-save-group");
    window.simulate_keystrokes("space d a w n space");
    click(&mut window, "screenshots-save-group");
    wait_for(&mut window, "screenshots.duplicate-name");
    window.simulate_keystrokes("escape");
    click(&mut window, "screenshots-rename-group");
    wait_for(&mut window, "screenshots-save-group");
    window.simulate_keystrokes("n i g h t");
    click(&mut window, "screenshots-save-group");
    wait_for(&mut window, "screenshots-active:night");
    verify_compact_languages(&mut window);
    wait_for(&mut window, "screenshot:Frame.png");
    let data = DataDir::isolated(root.path()).unwrap();
    let saved = axlauncher_state::load_settings(&data).unwrap();
    assert!(saved.data.screenshot_members("dawn").is_none());
    let group = saved.data.screenshot_members("night").unwrap();
    assert_eq!(group.len(), 1);
    assert!(group.iter().any(|key| key.ends_with("/Frame.png")));
    assert!(directory.join("screenshots/Frame.png").is_file());
    app.quit();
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
        let groups = window.debug_bounds("screenshots-groups").unwrap();
        let refresh = window.debug_bounds("screenshots-refresh").unwrap();
        let search = window.debug_bounds("screenshots.search").unwrap();
        assert!(groups.left() > title.right() && groups.size.width > px(50.));
        assert!(refresh.right() <= px(720.) && search.size.width > px(100.));
    }
}

#[test]
fn screenshot_sort_and_refresh_follow_files_across_days_and_position_changes() {
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(820.)));
    let directory = first_directory(&app, &view);
    super::browser::seed_browser(&directory);
    let photos = directory.join("screenshots");
    let dawn = photos.join("Dawn.png");
    fs::copy(photos.join("Frame.png"), &dawn).unwrap();
    fs::File::options()
        .write(true)
        .open(&dawn)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000))
        .unwrap();
    click(&mut window, "navigate-screenshots");
    wait_for(&mut window, "screenshots-day-today");
    wait_for(&mut window, "thumbnail-1");
    click(&mut window, "screenshots-sort");
    window.simulate_keystrokes("end enter");
    wait_for(&mut window, "screenshot:Dawn.png");
    assert!(window.debug_bounds("screenshots-day-today").is_none());
    let first = window.debug_bounds("screenshot:Dawn.png").unwrap();
    assert!(first.left() < window.debug_bounds("screenshot:Frame.png").unwrap().left());
    window.simulate_click(
        first.center(),
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
    );
    wait_for(&mut window, "screenshots-selected-1");
    fs::copy(&dawn, photos.join("Before.png")).unwrap();
    click(&mut window, "screenshots-refresh");
    wait_for(&mut window, "screenshot:Before.png");
    wait_for(&mut window, "screenshots-selected-1");
    click(&mut window, "screenshot:Dawn.png");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshots-clear").is_none());
    let moved = window.debug_bounds("screenshot:Dawn.png").unwrap();
    window.simulate_click(
        moved.center(),
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
    );
    wait_for(&mut window, "screenshots-selected-1");
    // Finish the previous scan's read so only the next scan can report a broken thumbnail.
    wait_for(&mut window, "thumbnail-1");
    fs::write(&dawn, b"replacement").unwrap();
    click(&mut window, "screenshots-refresh");
    wait_for(&mut window, "thumbnail-broken-1");
    assert!(window.debug_bounds("screenshots-clear").is_none());
    click(&mut window, "screenshots-date");
    wait_for(&mut window, "screenshots-day-today");
    app.quit();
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
    click(window, "screenshots-select-day-0");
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
