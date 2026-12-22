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
    let directory = app.read(|cx| {
        view.read(cx)
            .instances
            .entries()
            .next()
            .unwrap()
            .location()
            .working_directory()
            .to_owned()
    });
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
