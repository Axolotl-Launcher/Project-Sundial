// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    DesktopLifecycle, Modifiers, VisualTestContext, click, library_window, px, size, wait_for,
};
use axlauncher_ui::ActiveTheme;

#[path = "browser/selection.rs"]
mod selection;

fn choose_content_kind(window: &mut VisualTestContext, key: &'static str) {
    click(window, "inventory-kind");
    window.run_until_parked();
    let point = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let label = crate::i18n::tr(cx, key);
        axlauncher_ui::accessibility_snapshots(w)
            .into_iter()
            .find(|node| {
                node.visible()
                    && node.role() == Some(gpui::Role::MenuItem)
                    && node.label() == Some(label)
            })
            .unwrap_or_else(|| panic!("Missing content kind {key}"))
            .bounds()
            .center()
    });
    window.simulate_click(point, Modifiers::default());
}

#[test]
fn invalid_minecraft_settings_disable_schematic_import() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join(".minecraft");
    let directory = root.join("versions/External");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("External.json"),
        r#"{"id":"External","clientVersion":"1.20.1"}"#,
    )
    .unwrap();
    let settings = axlauncher_storage::ManagedFile::MinecraftInstanceSettings.path(&directory);
    let original = br#"{"schema_version":9}"#;
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, original).unwrap();
    let launcher = temp.path().join("launcher");
    let data = axlauncher_storage::DataDir::isolated(&launcher).unwrap();
    axlauncher_state::locations::update_locations(&data, |locations| {
        locations.save_minecraft_root(axlauncher_state::MinecraftRoot::new(root));
        Ok(())
    })
    .unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(&launcher, &lifecycle);
    window.update(|w, cx| {
        view.update(cx, |view, cx| {
            let entry = view
                .instances
                .entries()
                .find(|e| e.name() == "External")
                .unwrap();
            assert!(entry.content_instance().is_none());
            view.show_instance_content(entry.id(), w, cx);
        });
    });
    wait_for(&mut window, "inventory-kind");
    choose_content_kind(&mut window, "library.schematics");
    wait_for(&mut window, "browser-import-schematics");
    assert!(!super::settings::button_enabled(
        &mut window,
        "browser-import-schematics"
    ));
    assert_eq!(std::fs::read(settings).unwrap(), original);
    app.quit();
}

#[test]
fn instance_content_imports_and_selects_schematics_in_place() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    click(&mut window, "tile-cover:Alpha");
    let page = app.read(|cx| view.read(cx).page);
    choose_content_kind(&mut window, "library.schematics");
    wait_for(&mut window, "browser-import-schematics");
    let source = root.path().join("bridge.litematic");
    std::fs::write(&source, b"bridge").unwrap();
    click(&mut window, "browser-import-schematics");
    app.simulate_path_prompt_response(|_| Some(vec![source]));
    wait_for(&mut window, "browser-entry:bridge.litematic");
    for width in [640., 1128.] {
        window.simulate_resize(size(px(width), px(900.)));
        wait_for(&mut window, "browser-entry:bridge.litematic");
        let kind = window.debug_bounds("inventory-kind").unwrap();
        let import = window.debug_bounds("browser-import-schematics").unwrap();
        assert!(import.right() <= px(width) && kind.right() < import.left());
    }
    selection::toggle(&mut window, "bridge.litematic", false);
    wait_for(&mut window, "browser-copy");
    wait_for(&mut window, "browser-delete");
    click(&mut window, "browser-entry:bridge.litematic");
    click(&mut window, "navigate-back");
    wait_for(&mut window, "browser-entry:bridge.litematic");
    choose_content_kind(&mut window, "library.mods");
    wait_for(&mut window, "content-index-toolbar");
    assert_eq!(app.read(|cx| view.read(cx).page), page);
    app.quit();
}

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
    click(&mut window, "browser-entry:logs");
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
    wait_for(&mut window, "current-destination");
    assert!(window.debug_bounds("instance-origin").is_none());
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
        click(window, id);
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

#[test]
fn screenshot_browser_rejects_oversized_images_without_caching_paths() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    let directory = app.read(|cx| {
        view.read(cx)
            .instances
            .entries()
            .find(|e| e.name() == "Alpha")
            .unwrap()
            .location()
            .working_directory()
            .join("screenshots")
    });
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("Wide.png");
    image::RgbaImage::new(8193, 1).save(&path).unwrap();
    let source = gpui::ImageSource::from(path.clone());
    click(&mut window, "tile-cover:Alpha");
    click(&mut window, "library.screenshots");
    wait_for(&mut window, "thumbnail-broken-0");
    for _ in 0..2 {
        click(&mut window, "browser-entry:Wide.png");
        wait_for(&mut window, "screenshot-broken");
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        assert!(!app.read(|cx| source.is_asset_cached(cx)));
    }
    click(&mut window, "library.files");
    image::RgbaImage::new(800, 600).save(&path).unwrap();
    click(&mut window, "library.screenshots");
    wait_for(&mut window, "thumbnail-0");
    click(&mut window, "browser-entry:Wide.png");
    wait_for(&mut window, "instance-shot-preview");
    window.simulate_keystrokes("escape");
    click(&mut window, "library.files");
    assert!(!app.read(|cx| source.is_asset_cached(cx)));
    app.quit();
}
