// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn checkbox(
    window: &mut VisualTestContext,
    name: &str,
    checked: bool,
) -> gpui::Point<gpui::Pixels> {
    window.run_until_parked();
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let node = axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|n| {
                n.visible() && n.role() == Some(gpui::Role::CheckBox) && n.label() == Some(name)
            })
            .unwrap_or_else(|| panic!("Missing checkbox for {name}"));
        assert_eq!(node.checked(), Some(checked), "{name}");
        node.bounds().center()
    })
}

pub(super) fn toggle(window: &mut VisualTestContext, name: &str, checked: bool) {
    let position = checkbox(window, name, checked);
    window.simulate_click(position, Modifiers::default());
    checkbox(window, name, !checked);
}

fn verify_file_selection(window: &mut VisualTestContext) {
    wait_for(window, "browser-entry:a.txt");
    toggle(window, "a.txt", false);
    toggle(window, "b.txt", false);
    verify_file_highlight(window);
    toggle(window, "b.txt", true);
    checkbox(window, "a.txt", true);
    let b = window.debug_bounds("browser-entry:b.txt").unwrap().center();
    window.simulate_click(
        b,
        Modifiers {
            control: true,
            ..Default::default()
        },
    );
    checkbox(window, "b.txt", true);
    let c = window.debug_bounds("browser-entry:c.txt").unwrap().center();
    window.simulate_click(
        c,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    checkbox(window, "a.txt", false);
    checkbox(window, "b.txt", true);
    checkbox(window, "c.txt", true);
    toggle(window, "c.txt", true);
    toggle(window, "a.txt", false);
    assert!(window.opened_path().is_none());
}

fn verify_file_highlight(window: &mut VisualTestContext) {
    use axlauncher_ui::Palette;
    for (palette, width) in [(Palette::Light, 720.), (Palette::Dark, 1080.)] {
        window.simulate_resize(size(px(width), px(900.)));
        window.update(|_, cx| palette.apply(cx));
        let check = checkbox(window, "a.txt", true);
        let bounds = window.debug_bounds("browser-entry:a.txt").unwrap();
        assert!(bounds.contains(&check) && check.x < bounds.center().x);
        window.simulate_mouse_move(bounds.center(), None, Modifiers::default());
        let (fill, active, primary) = window.update(|w, cx| {
            w.draw(cx).clear(cx);
            let fill = w
                .painted_quads()
                .into_iter()
                .find(|q| q.bounds == bounds.scale(w.scale_factor()))
                .and_then(|q| q.background.as_solid())
                .unwrap();
            (fill, cx.theme().list_active, cx.theme().primary)
        });
        if palette == Palette::Dark {
            assert!(fill.l > active.l);
            assert!(fill.s > active.s);
            assert!((fill.h - primary.h).abs() < 0.05);
        } else {
            assert_eq!(fill, active);
        }
    }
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
    wait_for(&mut window, "browser-entry:builds");
    toggle(&mut window, "builds", false);
    click(&mut window, "browser-entry:builds");
    verify_file_selection(&mut window);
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
    assert!(window.opened_path().is_none());
    click(&mut window, "browser-entry:b.txt");
    assert_eq!(window.opened_path(), Some(directory.join("b.txt")));
    checkbox(&mut window, "b.txt", false);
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
fn schematic_checkbox_selects_and_single_click_opens_with_return_to_folder() {
    use axlauncher_ui::WindowExt;
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    app.update(|cx| axlauncher_ui::NavigationLayout::Sidebar.apply(cx));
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
    click(&mut window, "browser-entry:builds");
    wait_for(&mut window, "browser-entry:tower.schematic");
    toggle(&mut window, "tower.schematic", false);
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
    click(&mut window, "browser-entry:tower.schematic");
    click(&mut window, "instance-origin");
    wait_for(&mut window, "browser-entry:tower.schematic");
    assert_eq!(app.read(|cx| view.read(cx).page), page);
    app.quit();
}
