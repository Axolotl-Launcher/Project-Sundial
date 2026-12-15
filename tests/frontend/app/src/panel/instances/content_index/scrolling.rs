// SPDX-FileCopyrightText: 2026 Axolotl Team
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
        instances: crate::scan_instances(Some(&data), loaded.settings.as_ref()),
        loaded,
        events: lifecycle.events(),
        settings,
        modpacks: axlauncher_core::desktop::bootstrap::modpack_client(&lifecycle.events()),
        content: axlauncher_core::desktop::bootstrap::content_client(&lifecycle.events()),
    };
    let app = TestAppContext::single();
    let (handle, _) = app.update(|cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| content_with_rows(startup, window, cx))
        })
        .unwrap()
    });
    let mut window = VisualTestContext::from_window(handle, &app);
    for height in [800., 1232.] {
        window.simulate_resize(size(px(1150.), px(height)));
        window.update(|window, cx| window.draw(cx).clear(cx));
        verify_table_scrolling(&mut window);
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
    let toolbar = window.debug_bounds("content-index-toolbar").unwrap();
    let management = window
        .debug_bounds("content-index-management-toolbar")
        .unwrap();
    let status = window.debug_bounds("content-index-status").unwrap();
    let header = window.debug_bounds("content-index-header").unwrap();
    assert!(
        toolbar.bottom() < management.top(),
        "{toolbar:?} {management:?}"
    );
    assert!(
        management.bottom() < status.top(),
        "{management:?} {status:?}"
    );
    assert!(status.bottom() < header.top());
    for (name, region) in [
        ("content-index-refresh-button", toolbar),
        ("content-index-revalidate-button", toolbar),
        ("content-index-delete-selected", management),
        ("content-index-upgrade-selected", management),
        ("content-index-upgrade-all", management),
        ("content-index-reveal-selected", management),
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

fn verify_table_scrolling(window: &mut gpui::VisualTestContext) {
    use axlauncher_ui::{point, px};
    use gpui::{Modifiers, ScrollDelta, ScrollEvent};

    let rail = window.debug_bounds("content-index-scrollbar").unwrap();
    let first = window
        .debug_bounds("content-index-row:mods/example-0.jar")
        .unwrap();
    let header = window.debug_bounds("instance-detail-header").unwrap();
    assert_eq!(header.bottom(), rail.top());
    if rail.size.height > px(900.) {
        assert!(
            window
                .debug_bounds("content-index-row:mods/example-12.jar")
                .is_some()
        );
    }
    assert!(
        window
            .debug_bounds("content-index-row:mods/example-48.jar")
            .is_none()
    );
    window.simulate_event(ScrollEvent {
        position: first.center(),
        delta: ScrollDelta::Lines(point(0., -500.)),
        ..Default::default()
    });
    window.update(|window, cx| window.draw(cx).clear(cx));
    let last = window
        .debug_bounds("content-index-row:mods/example-48.jar")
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
