// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn seed_browser(root: &std::path::Path) {
    use std::fs;
    for folder in [
        "logs",
        "saves/First",
        "screenshots",
        "first/second/third/fourth/fifth",
    ] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    fs::write(root.join("logs/latest.log"), "INFO Ready\nWARN Slow\n").unwrap();
    fs::write(root.join("saves/First/level.dat"), "level").unwrap();
    fs::write(
        root.join("screenshots/Frame.png"),
        include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png"),
    )
    .unwrap();
}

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
    seed_browser(&directory);
    let photos = directory.join("screenshots");
    for file in ["Dawn.png", "Night.png"] {
        std::fs::copy(photos.join("Frame.png"), photos.join(file)).unwrap();
    }
    click(&mut window, "screenshots-refresh");
    wait_for(&mut window, "screenshot:Frame.png");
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
    verify_selection(&mut window);
    verify_groups(&mut window);
    click(&mut window, "screenshots.search");
    window.simulate_keystrokes("d a w n");
    wait_for(&mut window, "screenshot:Dawn.png");
    assert!(window.debug_bounds("screenshot:Frame.png").is_none());
    click(&mut window, "screenshot:Dawn.png");
    wait_for(&mut window, "instance-shot-preview");
    window.simulate_keystrokes("escape");
    click(&mut window, "navigate-instances");
    wait_for(&mut window, "tile-cover:Alpha");
    app.quit();
}

fn verify_groups(window: &mut VisualTestContext) {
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

fn verify_selection(window: &mut VisualTestContext) {
    let mut cards = [
        "screenshot:Dawn.png",
        "screenshot:Frame.png",
        "screenshot:Night.png",
    ]
    .map(|name| window.debug_bounds(name).unwrap().center());
    cards.sort_by(|a, b| f32::from(a.x).total_cmp(&f32::from(b.x)));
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
    click(window, "screenshots-clear");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("screenshots-clear").is_none());
}
