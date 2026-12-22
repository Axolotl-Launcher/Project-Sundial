// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::panel::shell::Page;
use axlauncher_core::desktop::{bootstrap, events::DesktopLifecycle};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use axlauncher_ui::{Palette, WindowOptions, kit, px, size};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

#[path = "library/tiles.rs"]
mod tiles;

fn startup(data: DataDir, lifecycle: &DesktopLifecycle) -> crate::Startup {
    let profiles = data.path(DataPath::Profiles);
    for name in ["Alpha", "Beta", "Gamma", "Delta"] {
        profile::create(profiles, name, Game::new("1.21.11")).unwrap();
    }
    let events = lifecycle.events();
    let (loaded, settings) = bootstrap::load_startup_with_events(data.clone(), &events);
    crate::Startup {
        palette: Palette::Dark,
        instances: crate::scan_instances(Some(&data), loaded.settings.as_ref()),
        loaded,
        settings,
        modpacks: bootstrap::modpack_client(&events),
        content: bootstrap::content_client(&events),
        events,
    }
}

fn library_root(
    startup: crate::Startup,
    window: &mut Window,
    cx: &mut Context<'_, RootView>,
) -> RootView {
    let mut view = RootView::new(startup, window, cx);
    view.page = Page::Instances;
    view
}

pub(super) fn library_window(
    root: &std::path::Path,
    lifecycle: &DesktopLifecycle,
) -> (TestAppContext, Entity<RootView>, VisualTestContext) {
    let startup = startup(DataDir::isolated(root).unwrap(), lifecycle);
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| library_root(startup, window, cx))
        })
        .unwrap()
    });
    let window = VisualTestContext::from_window(handle, &app);
    (app, view, window)
}

#[test]
fn library_resizes_filters_and_opens_the_selected_tile() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    for width in [720., 1280.] {
        window.simulate_resize(size(px(width), px(960.)));
        window.update(|w, cx| w.draw(cx).clear(cx));
        assert_library_layout(&mut window, width);
    }
    click(&mut window, "instances.view-list");
    wait_for(&mut window, "row-badge:Alpha");
    click(&mut window, "instances.view-grid");
    wait_for(&mut window, "tile-cover:Alpha");
    let menu = window.debug_bounds("tile-more:Alpha").unwrap();
    window.simulate_click(menu.center(), Modifiers::default());
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert_eq!(view.read(cx).page, Page::Instances);
        assert!(
            axlauncher_ui::accessibility_snapshots(w)
                .iter()
                .any(|n| n.visible() && n.label() == Some(tr(cx, "library.favorite")))
        );
    });
    window.simulate_keystrokes("escape");
    let search = window.debug_bounds("library.search").unwrap();
    window.simulate_click(search.center(), Modifiers::default());
    window.simulate_keystrokes("a l p h a");
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("instance-tile:Beta").is_none());
    let cover = window.debug_bounds("tile-cover:Alpha").unwrap();
    window.simulate_click(cover.center(), Modifiers::default());
    app.read(|cx| assert!(matches!(view.read(cx).page, Page::InstanceContent(_))));
    click(&mut window, "instance-content-back");
    wait_for(&mut window, "instance-tile:Alpha");
    assert!(window.debug_bounds("instance-tile:Beta").is_none());
    app.quit();
}

fn assert_library_layout(window: &mut VisualTestContext, width: f32) {
    let filters = window.debug_bounds("library-filters").unwrap();
    let search = window.debug_bounds("library.search").unwrap();
    assert!(
        search.size.width > px(100.)
            && search.left() > filters.left()
            && search.right() <= filters.right()
    );
    let cover = window.debug_bounds("tile-cover:Alpha").unwrap();
    let badge = window.debug_bounds("tile-badge:Alpha").unwrap();
    assert!(
        badge.top() < cover.bottom() && badge.bottom() > cover.bottom(),
        "{badge:?} {cover:?}"
    );
    let tile = window.debug_bounds("instance-tile:Alpha").unwrap();
    assert!(
        tile.top() > filters.bottom() && tile.right() <= px(width),
        "{tile:?}"
    );
    if width > 1000. {
        let first = [
            "instance-tile:Alpha",
            "instance-tile:Beta",
            "instance-tile:Gamma",
            "instance-tile:Delta",
        ]
        .into_iter()
        .filter_map(|name| window.debug_bounds(name))
        .filter(|other| other.top() == tile.top())
        .count();
        assert_eq!(first, 3);
    }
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
    click(&mut window, "instance-detail-settings");
    wait_for(&mut window, "instance-settings");
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    wait_for(&mut window, "log-preview");
    assert!(window.debug_bounds("instance-settings").is_none());
    click(&mut window, "instances.content");
    wait_for(&mut window, "content-index-toolbar");
    assert_eq!(app.read(|cx| view.read(cx).page), page);
    app.quit();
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

fn seed_browser(root: &std::path::Path) {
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
        include_bytes!("../../../../../../frontend/ui/assets/loaders/fabric.png"),
    )
    .unwrap();
}

pub(super) fn wait_for(window: &mut VisualTestContext, selector: &'static str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        window.run_until_parked();
        window.update(|w, cx| w.draw(cx).clear(cx));
        if window.debug_bounds(selector).is_some() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "Missing {selector}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub(super) fn click(window: &mut VisualTestContext, selector: &'static str) {
    wait_for(window, selector);
    let bounds = window.debug_bounds(selector).unwrap();
    assert!(
        bounds.size.height > px(0.) && bounds.size.width > px(0.),
        "{selector}: {bounds:?}"
    );
    window.simulate_click(bounds.center(), Modifiers::default());
}

#[test]
fn upgrade_reviews_before_applying_and_keeps_the_original_by_default() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(620.)));
    click(&mut window, "tile-cover:Alpha");
    click(&mut window, "instance-detail-settings");
    click(&mut window, "instance-upgrade-open");
    wait_for(&mut window, "upgrade-profile-form");
    assert!(matches!(
        app.read(|cx| view.read(cx).page),
        Page::InstanceUpgrade(_)
    ));
    assert!(window.debug_bounds("instance-settings").is_none());
    let editor = window.debug_bounds("upgrade-editor").unwrap();
    assert!(
        editor.bottom() <= px(620.) && editor.right() <= px(720.),
        "{editor:?}"
    );
    click(&mut window, "upgrade-version-mode");
    click(&mut window, "manual-game-version");
    window.simulate_keystrokes("secondary-a 1 . 2 1 . 5");
    click(&mut window, "upgrade-check");
    click(&mut window, "upgrade-next");
    wait_for(&mut window, "upgrade-copy-name");
    assert!(window.debug_bounds("upgrade-backup").is_none());
    click(&mut window, "upgrade.original");
    wait_for(&mut window, "upgrade-backup");
    assert!(window.debug_bounds("upgrade-copy-name").is_none());
    click(&mut window, "upgrade-back");
    click(&mut window, "upgrade-next");
    wait_for(&mut window, "upgrade-backup");
    click(&mut window, "upgrade.copy");
    wait_for(&mut window, "upgrade-copy-name");
    let apply = window.debug_bounds("upgrade-apply").unwrap();
    assert!(
        apply.bottom() <= editor.bottom() && apply.right() <= editor.right(),
        "{apply:?}"
    );
    window.simulate_keystrokes("escape");
    wait_for(&mut window, "instance-detail-header");
    assert!(window.debug_bounds("upgrade-editor").is_none());
    app.quit();
}

#[test]
fn export_page_writes_the_archive_and_returns_to_the_same_instance() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    window.simulate_resize(size(px(720.), px(620.)));
    let directory = app.read(|cx| {
        view.read(cx)
            .instances
            .entries()
            .find(|e| e.name() == "Alpha")
            .unwrap()
            .location()
            .directory()
            .to_owned()
    });
    std::fs::create_dir_all(directory.join("config")).unwrap();
    std::fs::write(directory.join("config/example.toml"), "enabled = true").unwrap();
    click(&mut window, "tile-cover:Alpha");
    let origin = app.read(|cx| view.read(cx).page);
    click(&mut window, "instance-detail-settings");
    click(&mut window, "instance-export-open");
    wait_for(&mut window, "instance-export-page");
    assert!(matches!(
        app.read(|cx| view.read(cx).page),
        Page::InstanceExport(_)
    ));
    assert!(window.debug_bounds("instance-settings").is_none());
    wait_for(&mut window, "export-categories");
    click(&mut window, "instance-export-next");
    wait_for(&mut window, "export-files");
    click(&mut window, "instance-export-next");
    wait_for(&mut window, "instance-export-confirm");
    click(&mut window, "instance-export-confirm");
    assert!(app.did_prompt_for_new_path());
    let out = tempfile::tempdir().unwrap();
    let archive = out.path().join("Alpha.mrpack");
    app.simulate_new_path_selection(|_| Some(archive.clone()));
    wait_for(&mut window, "export-result");
    assert!(std::fs::metadata(archive).unwrap().len() > 0);
    check_title_layout(&mut window);
    click(&mut window, "workflow-back");
    wait_for(&mut window, "instance-detail-header");
    assert_eq!(app.read(|cx| view.read(cx).page), origin);
    app.quit();
}
fn check_title_layout(window: &mut VisualTestContext) {
    let path = window.debug_bounds("page-breadcrumbs").unwrap();
    let drag = window.debug_bounds("shell-title-bar-drag").unwrap();
    assert_eq!(path.center().y, drag.center().y + px(1.));
    assert!(
        path.bottom() <= px(44.) && path.right() <= drag.left(),
        "{path:?} {drag:?}"
    );
    assert!(drag.size.width >= px(54.), "{drag:?}");
    assert!(window.debug_bounds("workflow-back").unwrap().size.width >= px(44.));
}

#[test]
fn list_opens_details_and_settings_import_an_icon() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (app, view, mut window) = library_window(root.path(), &lifecycle);
    click(&mut window, "instances.view-list");
    for width in [720., 1280.] {
        window.simulate_resize(size(px(width), px(960.)));
        wait_for(&mut window, "instance-row:Beta");
        let row = window.debug_bounds("instance-row:Beta").unwrap();
        let badge = window.debug_bounds("row-badge:Beta").unwrap();
        let play = window.debug_bounds("row-play:Beta").unwrap();
        assert_eq!(badge.size.width, px(48.));
        assert!(play.size.width >= px(84.) && play.right() < row.right());
        assert_eq!(play.center().y, badge.center().y);
    }
    click(&mut window, "row-badge:Beta");
    wait_for(&mut window, "instance-detail-settings");
    let directory = app.read(|cx| {
        let view = view.read(cx);
        let selected = view.instances.selected().unwrap();
        assert_eq!(selected.name(), "Beta");
        assert_eq!(view.page, Page::InstanceContent(selected.id()));
        selected.location().directory().to_owned()
    });
    click(&mut window, "instance-detail-settings");
    click(&mut window, "instance-settings.icon");
    let source = root.path().join("art.png");
    std::fs::write(
        &source,
        include_bytes!("../../../../../../frontend/ui/assets/loaders/fabric.png"),
    )
    .unwrap();
    app.simulate_path_prompt_response(|_| Some(vec![source]));
    wait_for(&mut window, "instance-settings.reset-icon");
    assert!(directory.join("AXLauncher/icon.png").is_file());
}
