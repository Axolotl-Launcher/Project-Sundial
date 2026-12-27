// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    DesktopLifecycle, Modifiers, VisualTestContext, click, library_window, px, size, wait_for,
};
use axlauncher_ui::ActiveTheme;

#[test]
fn instance_sections_browse_real_data_and_settings_dismisses_in_place() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(800.)));
    let directory = app.read(|cx| {
        view.read(cx)
            .instances
            .entries()
            .find(|e| e.name() == "Alpha")
            .unwrap()
            .location()
            .working_directory()
            .to_owned()
    });
    seed_browser(&directory);
    click(&mut window, "tile-cover:Alpha");
    let page = app.read(|cx| view.read(cx).page);
    click(&mut window, "library.files");
    verify_deep_path(&mut window);
    double_click(&mut window, "browser-entry:logs");
    wait_for(&mut window, "browser-parent");
    wait_for(&mut window, "browser-entry:latest.log");
    click(&mut window, "browser-parent");
    wait_for(&mut window, "browser-entry:logs");
    click(&mut window, "library.worlds");
    click(&mut window, "browser-entry:First");
    wait_for(&mut window, "browser-entry:level.dat");
    click(&mut window, "browser-trail-0");
    wait_for(&mut window, "browser-entry:First");
    click(&mut window, "library.screenshots");
    click(&mut window, "browser-entry:Frame.png");
    wait_for(&mut window, "instance-shot-preview");
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    click(&mut window, "library.logs");
    wait_for(&mut window, "log-preview");
    verify_log_highlights(&mut window);
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "instance-settings");
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    wait_for(&mut window, "log-preview");
    assert!(window.debug_bounds("instance-settings").is_none());
    click(&mut window, "instances.content");
    wait_for(&mut window, "content-index-toolbar");
    assert_eq!(app.read(|cx| view.read(cx).page), page);
    click(&mut window, "content-index-browse");
    wait_for(&mut window, "instance-origin");
    click(&mut window, "navigate-back");
    wait_for(&mut window, "content-index-toolbar");
    assert_eq!(app.read(|cx| view.read(cx).page), page);
    app.quit();
}

fn verify_log_highlights(window: &mut VisualTestContext) {
    let selected = "browser-entry:latest.log";
    let other = "browser-entry:previous.log";
    click(window, selected);
    let active = window.debug_bounds(selected).unwrap();
    let (active_fill, hover_fill) =
        window.update(|_, cx| (cx.theme().list_active, cx.theme().list_hover));
    for target in [other, selected] {
        let row = window.debug_bounds(target).unwrap();
        window.simulate_mouse_move(row.center(), None, Modifiers::default());
        let (quads, scale) = window.update(|w, cx| {
            w.draw(cx).clear(cx);
            (w.painted_quads(), w.scale_factor())
        });
        let has_fill = |bounds, color| {
            quads
                .iter()
                .any(|q| q.bounds == bounds && q.background.as_solid() == Some(color))
        };
        assert!(has_fill(active.scale(scale), active_fill));
        if target == other {
            assert!(has_fill(row.scale(scale), hover_fill));
        }
    }
}

fn verify_deep_path(window: &mut VisualTestContext) {
    for id in [
        "browser-entry:first",
        "browser-entry:second",
        "browser-entry:third",
        "browser-entry:fourth",
        "browser-entry:fifth",
    ] {
        double_click(window, id);
    }
    wait_for(window, "browser-trail-5");
    assert!(window.debug_bounds("browser-trail-1").is_none());
    click(window, "browser-trail-more");
    window.update(|w, cx| w.draw(cx).clear(cx));
    let second = window.update(|w, _| {
        axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|node| {
                node.visible()
                    && node.role() == Some(gpui::Role::MenuItem)
                    && node.label() == Some("second")
            })
            .unwrap()
            .bounds()
    });
    window.simulate_click(second.center(), Modifiers::default());
    wait_for(window, "browser-entry:third");
    click(window, "browser-trail-0");
    wait_for(window, "browser-entry:logs");
}

fn double_click(window: &mut VisualTestContext, selector: &'static str) {
    click(window, selector);
    window.update(|w, cx| w.draw(cx).clear(cx));
    let position = window.debug_bounds(selector).unwrap().center();
    window.simulate_event(gpui::MouseDownEvent {
        position,
        button: gpui::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    window.simulate_event(gpui::MouseUpEvent {
        position,
        button: gpui::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
}

#[test]
fn file_context_menu_copies_the_selection_or_the_new_target() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(900.)));
    click(&mut window, "tile-cover:Alpha");
    let directory = app.read(|cx| {
        view.read(cx)
            .instances
            .selected()
            .unwrap()
            .location()
            .working_directory()
            .join("builds")
    });
    std::fs::create_dir(&directory).unwrap();
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(directory.join(name), name).unwrap();
    }
    click(&mut window, "library.files");
    double_click(&mut window, "browser-entry:builds");
    click(&mut window, "browser-entry:a.txt");
    let b = window.debug_bounds("browser-entry:b.txt").unwrap().center();
    window.simulate_click(
        b,
        Modifiers {
            control: true,
            ..Default::default()
        },
    );
    verify_copy_shortcuts(&mut window, &directory);
    let paths = copy_paths(&mut window, "browser-entry:a.txt");
    assert_eq!(paths.lines().count(), 2);
    assert!(paths.contains("a.txt") && paths.contains("b.txt"));
    wait_for(&mut window, "browser-delete");
    let last = window.debug_bounds("browser-entry:c.txt").unwrap();
    let blank = gpui::point(last.center().x, last.bottom() + px(30.));
    window.simulate_click(blank, Modifiers::default());
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("browser-delete").is_none());
    window.simulate_click(
        last.center(),
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    let after_clear = copy_paths(&mut window, "browser-entry:c.txt");
    assert_eq!(after_clear.lines().count(), 1);
    assert!(after_clear.ends_with("c.txt"));
    let other = copy_paths(&mut window, "browser-entry:a.txt");
    assert_eq!(other.lines().count(), 1);
    assert!(other.ends_with("a.txt"));
    app.quit();
}

fn verify_copy_shortcuts(window: &mut VisualTestContext, directory: &std::path::Path) {
    let expected = format!(
        "{}\n{}",
        directory.join("a.txt").display(),
        directory.join("b.txt").display()
    );
    for shortcut in ["ctrl-c", "cmd-c"] {
        window.simulate_keystrokes(shortcut);
        assert!(!window.did_prompt_for_paths(), "{shortcut}");
        let paths = window.read_from_clipboard().unwrap().text().unwrap();
        assert_eq!(paths, expected, "{shortcut}");
        window.write_to_clipboard(axlauncher_ui::ClipboardItem::new_string(String::new()));
    }
}

fn copy_paths(window: &mut VisualTestContext, selector: &'static str) -> String {
    wait_for(window, selector);
    let at = window.debug_bounds(selector).unwrap().center();
    window.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::default());
    window.simulate_mouse_up(at, gpui::MouseButton::Right, Modifiers::default());
    window.run_until_parked();
    let item = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|n| n.label() == Some(crate::i18n::tr(cx, "browser.copy-path")))
            .unwrap()
            .bounds()
    });
    window.simulate_mouse_move(item.center(), None, Modifiers::default());
    window.simulate_click(item.center(), Modifiers::default());
    window.run_until_parked();
    window.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
}

#[test]
fn schematic_opens_on_double_click_and_returns_to_the_same_folder() {
    use axlauncher_ui::WindowExt;
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(1080.), px(900.)));
    click(&mut window, "tile-cover:Alpha");
    let page = app.read(|cx| view.read(cx).page);
    let directory = app.read(|cx| {
        view.read(cx)
            .instances
            .selected()
            .unwrap()
            .location()
            .working_directory()
            .join("builds")
    });
    std::fs::create_dir(&directory).unwrap();
    let file = directory.join("tower.schematic");
    std::fs::write(&file, b"fixture").unwrap();
    click(&mut window, "library.files");
    double_click(&mut window, "browser-entry:builds");
    click(&mut window, "browser-entry:tower.schematic");
    wait_for(&mut window, "browser-delete");
    assert_eq!(app.read(|cx| view.read(cx).page), page);
    click(&mut window, "browser-delete");
    window.update(|w, cx| assert!(w.has_active_dialog(cx)));
    let cancel = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|n| {
                n.path()
                    .contains(&gpui::ElementId::from("quiet-confirmation-cancel"))
            })
            .unwrap()
            .bounds()
    });
    window.simulate_click(cancel.center(), Modifiers::default());
    window.run_until_parked();
    assert!(file.exists());
    double_click(&mut window, "browser-entry:tower.schematic");
    click(&mut window, "instance-origin");
    wait_for(&mut window, "browser-entry:tower.schematic");
    assert_eq!(app.read(|cx| view.read(cx).page), page);
    app.quit();
}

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
    fs::write(root.join("logs/previous.log"), "INFO Done\n").unwrap();
    fs::write(root.join("saves/First/level.dat"), "level").unwrap();
    fs::write(
        root.join("screenshots/Frame.png"),
        include_bytes!("../../../../../../../frontend/ui/assets/loaders/fabric.png"),
    )
    .unwrap();
}
