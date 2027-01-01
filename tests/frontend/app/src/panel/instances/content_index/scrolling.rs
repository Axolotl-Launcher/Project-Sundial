// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::content_with_rows;
use axlauncher_ui::AppContext;

#[test]
fn the_parent_scrolls_all_rows_below_the_fixed_instance_header() {
    use axlauncher_core::desktop::events::DesktopLifecycle;
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};
    use axlauncher_ui::{Palette, WindowOptions, kit, px, size};
    use gpui::{TestAppContext, VisualTestContext};

    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let profiles = data.path(DataPath::Profiles);
    profile::create(profiles, "Fabulously Optimized", Game::new("1.21.11")).unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let (loaded, settings) = axlauncher_core::desktop::bootstrap::load_startup_with_events(
        data.clone(),
        &lifecycle.events(),
    );
    let startup = crate::Startup {
        palette: Palette::Dark,
        mode: axlauncher_mode::ModeSource::default(),
        instances: crate::scan_instances(Some(&data), loaded.settings.as_ref()),
        loaded,
        events: lifecycle.events(),
        settings,
        modpacks: axlauncher_core::desktop::bootstrap::modpack_client(&lifecycle.events()),
        content: axlauncher_core::desktop::bootstrap::content_client(&lifecycle.events()),
    };
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let view = cx.new(|cx| content_with_rows(startup, window, cx));
            crate::enable_standard_balanced_motion(cx);
            view
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    for height in [800., 1232.] {
        window.simulate_resize(size(px(1150.), px(height)));
        window.update(|window, cx| window.draw(cx).clear(cx));
        verify_table_scrolling(&app, &mut window);
    }
    window.update(|window, _| verify_instance_navigation(window));
    verify_row_actions(&mut window);
    use axlauncher_core::desktop::settings::LauncherLanguage;
    for (width, language) in [
        (1150., LauncherLanguage::SimplifiedChinese),
        (720., LauncherLanguage::SimplifiedChinese),
        (720., LauncherLanguage::English),
    ] {
        window.simulate_resize(size(px(width), px(700.)));
        window.update(|window, cx| {
            crate::i18n::set_language(language, cx);
            window.draw(cx).clear(cx);
        });
        verify_toolbar_layout(&mut window);
    }
    app.quit();
}

fn verify_instance_navigation(window: &gpui::Window) {
    let tiles = axlauncher_ui::accessibility_snapshots(window);
    let instances = axlauncher_ui::ElementId::from("navigate-instances");
    let content = axlauncher_ui::ElementId::from("navigate-instance-content");
    assert!(
        tiles
            .iter()
            .any(|tile| tile.path().last() == Some(&instances) && tile.checked() == Some(true))
    );
    assert!(!tiles.iter().any(|tile| tile.path().contains(&content)));
}

fn verify_row_actions(window: &mut gpui::VisualTestContext) {
    let trigger = window
        .debug_bounds("content-index-row-menu:mods/example-0.jar")
        .unwrap();
    let menu_open = |window: &mut gpui::Window, cx: &mut gpui::App| {
        window.draw(cx).clear(cx);
        let label = crate::i18n::tr(cx, "content-index.reveal");
        axlauncher_ui::accessibility_snapshots(window)
            .iter()
            .any(|node| {
                node.role() == Some(gpui::Role::MenuItem)
                    && node.label() == Some(label)
                    && node.visible()
            })
    };
    window.simulate_click(trigger.center(), gpui::Modifiers::default());
    assert!(window.update(menu_open));
    window.simulate_keystrokes("escape");
    assert!(!window.update(menu_open));
}

fn verify_toolbar_layout(window: &mut gpui::VisualTestContext) {
    let actions = ["instance-detail-folder", "instance-detail-settings"]
        .map(|id| window.debug_bounds(id).unwrap());
    for action in actions {
        assert_eq!(
            action.size,
            axlauncher_ui::size(axlauncher_ui::px(38.), axlauncher_ui::px(38.))
        );
    }
    let [folder, settings] = actions;
    assert!(window.debug_bounds("instance-more").is_none());
    assert!(folder.right() < settings.left());
    assert!(
        settings.right()
            <= window
                .debug_bounds("instance-detail-header")
                .unwrap()
                .right()
    );
    let toolbar = window.debug_bounds("content-index-toolbar").unwrap();
    let header = window.debug_bounds("content-index-header").unwrap();
    assert!(toolbar.bottom() < header.top());
    assert!(
        window
            .debug_bounds("content-index-management-toolbar")
            .is_none()
    );
    for (name, region) in [
        ("inventory-kind", toolbar),
        ("library.search-content", toolbar),
        ("content-index-upgrade-all", toolbar),
        ("content-index-browse", toolbar),
        ("inventory-refresh", header),
        ("inventory-sort", header),
        ("content-index-status", header),
    ] {
        let button = window.debug_bounds(name).unwrap();
        assert!(
            button.top() >= region.top()
                && button.bottom() <= region.bottom()
                && button.left() >= region.left()
                && button.right() <= region.right(),
            "{name}: {button:?} outside {region:?}"
        );
    }
}

fn verify_table_scrolling(app: &gpui::TestAppContext, window: &mut gpui::VisualTestContext) {
    use axlauncher_ui::{point, px};
    use gpui::{Modifiers, ScrollDelta, ScrollEvent};

    let rail = window.debug_bounds("content-index-scrollbar").unwrap();
    let first = window
        .debug_bounds("content-index-row:mods/example-0.jar")
        .unwrap();
    let header = window.debug_bounds("instance-detail-header").unwrap();
    assert_eq!(header.bottom(), rail.top());
    if rail.size.height > px(850.) {
        assert!(
            window
                .debug_bounds("content-index-row:mods/example-16.jar")
                .is_some()
        );
    }
    assert!(
        window
            .debug_bounds("content-index-row:mods/example-9.jar")
            .is_none()
    );
    window.simulate_event(ScrollEvent {
        position: first.center(),
        delta: ScrollDelta::Lines(point(0., -500.)),
        ..Default::default()
    });
    app.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    window.update(|window, cx| window.draw(cx).clear(cx));
    let last = window
        .debug_bounds("content-index-row:mods/example-9.jar")
        .unwrap();
    assert!(last.bottom() <= rail.bottom() && last.top() > rail.top());
    assert_eq!(window.debug_bounds("instance-detail-header"), Some(header));
    window.simulate_click(
        point(rail.center().x, rail.top() + px(4.)),
        Modifiers::default(),
    );
    window.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(
        window.debug_bounds("content-index-row:mods/example-0.jar"),
        Some(first)
    );
}

#[test]
fn inventory_filters_clear_hidden_selections_and_return_to_the_first_page() {
    use axlauncher_core::desktop::events::DesktopLifecycle;
    use axlauncher_ui::{WindowOptions, kit, px, size};
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let root = tempfile::tempdir().unwrap();
    let data = axlauncher_storage::DataDir::isolated(root.path()).unwrap();
    let startup = super::content_startup(data, lifecycle.events());
    let (handle, root_view) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| content_with_rows(startup, window, cx))
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    let view = app.read(|cx| root_view.read(cx).content_index.clone());
    window.simulate_resize(size(px(920.), px(760.)));
    view.update(&mut window, |panel, cx| {
        let mut entries: Vec<_> = (0..54).map(super::fixture_row).collect();
        entries.last_mut().unwrap().enabled = false;
        panel.entries = entries.into();
        panel.select_row("mods/example-1.jar", true, cx);
    });
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(
        window
            .debug_bounds("content-index-management-toolbar")
            .is_some()
    );
    view.update(&mut window, |panel, cx| {
        panel.page_scroll.scroll_to_bottom();
        cx.notify();
    });
    window.update(|w, cx| w.draw(cx).clear(cx));
    let next = window.debug_bounds("library.next").unwrap();
    assert!(next.top() > px(0.) && next.bottom() <= px(760.), "{next:?}");
    window.simulate_click(next.center(), Modifiers::default());
    window.update(|w, cx| w.draw(cx).clear(cx));
    app.read(|cx| assert_eq!(view.read(cx).inventory.page, 1, "{next:?}"));
    let filter = window.debug_bounds("library.disabled").unwrap();
    window.simulate_click(filter.center(), Modifiers::default());
    window.update(|w, cx| w.draw(cx).clear(cx));
    app.read(|cx| {
        let panel = view.read(cx);
        assert!(panel.selected.is_empty());
        assert_eq!(panel.inventory.page, 0);
        assert_eq!(panel.inventory.filtered(&panel.entries, cx), vec![53]);
    });
    assert!(
        window
            .debug_bounds("content-index-row:mods/example-53.jar")
            .is_some()
    );
    app.quit();
}
