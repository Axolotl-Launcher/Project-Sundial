// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn screenshot_instance_groups_collapse_select_and_search_independently() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(820.)));
    for (name, file) in [("Alpha", "Forest.png"), ("Beta", "Summit.png")] {
        let directory = app.read(|cx| {
            view.read(cx)
                .instances
                .entries()
                .find(|entry| entry.name() == name)
                .unwrap()
                .location()
                .working_directory()
                .to_owned()
        });
        browser::seed_browser(&directory);
        let photos = directory.join("screenshots");
        std::fs::rename(photos.join("Frame.png"), photos.join(file)).unwrap();
    }
    click(&mut window, "navigate-screenshots");
    hover::wait_for_thumbnails(&mut window, &view, &["thumbnail-0", "thumbnail-1"]);
    wait_for(&mut window, "screenshots-day-today");
    click(&mut window, "screenshots-grouping");
    window.simulate_keystrokes("home down enter");
    wait_for(&mut window, "screenshots-instance:Alpha");
    wait_for(&mut window, "screenshots-instance:Beta");
    assert!(window.debug_bounds("screenshots-day-today").is_none());
    let alpha = window.debug_bounds("screenshot:Forest.png").unwrap();
    let beta = window.debug_bounds("screenshot:Summit.png").unwrap();
    let heading = window.debug_bounds("screenshots-instance:Beta").unwrap();
    assert!(alpha.bottom() <= heading.top() && heading.bottom() <= beta.top());
    click(&mut window, "screenshots-select-section-0");
    wait_for(&mut window, "screenshots-selected-1");
    click(&mut window, "screenshots-instance:Alpha");
    wait_until(&mut window, "collapsed Alpha section", |window| {
        window.update(|w, cx| w.draw(cx).clear(cx));
        window
            .debug_bounds("screenshots-select-section-0")
            .is_none()
            && window.debug_bounds("screenshot:Summit.png").is_some()
    });
    assert!(window.debug_bounds("screenshot:Forest.png").is_none());
    assert!(window.debug_bounds("screenshots-clear").is_none());
    click(&mut window, "screenshots-sort");
    window.simulate_keystrokes("end enter");
    wait_for(&mut window, "screenshots-instance:Alpha");
    assert!(window.debug_bounds("screenshot:Forest.png").is_none());
    click(&mut window, "screenshots.search");
    window.simulate_keystrokes("b e t a");
    wait_for(&mut window, "screenshot:Summit.png");
    assert!(window.debug_bounds("screenshots-instance:Alpha").is_none());
    app.quit();
}

#[test]
fn screenshot_sort_and_refresh_follow_files_across_days_and_position_changes() {
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(820.)));
    let directory = first_directory(&app, &view);
    browser::seed_browser(&directory);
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
    hover::wait_for_thumbnails(&mut window, &view, &["thumbnail-0", "thumbnail-1"]);
    wait_for(&mut window, "screenshots-day-today");
    click(&mut window, "screenshots-grouping");
    window.simulate_keystrokes("end enter");
    wait_for(&mut window, "screenshot:Dawn.png");
    assert!(window.debug_bounds("screenshots-day-today").is_none());
    let first = window.debug_bounds("screenshot:Dawn.png").unwrap();
    assert!(first.left() < window.debug_bounds("screenshot:Frame.png").unwrap().left());
    let ctrl = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    window.simulate_click(first.center(), ctrl);
    wait_for(&mut window, "screenshots-selected-1");
    fs::copy(&dawn, photos.join("Before.png")).unwrap();
    click(&mut window, "screenshots-refresh");
    wait_for(&mut window, "screenshot:Before.png");
    wait_for(&mut window, "screenshots-selected-1");
    click(&mut window, "screenshot:Dawn.png");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshots-clear").is_none());
    let moved = window.debug_bounds("screenshot:Dawn.png").unwrap();
    window.simulate_click(moved.center(), ctrl);
    wait_for(&mut window, "screenshots-selected-1");
    wait_for(&mut window, "thumbnail-1");
    fs::write(&dawn, b"replacement").unwrap();
    click(&mut window, "screenshots-refresh");
    wait_for(&mut window, "thumbnail-broken-1");
    assert!(window.debug_bounds("screenshots-clear").is_none());
    click(&mut window, "screenshots-grouping");
    window.simulate_keystrokes("home enter");
    wait_for(&mut window, "screenshots-day-today");
    app.quit();
}
