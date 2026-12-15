// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::panel::shell::Page;
use axlauncher_core::desktop::{bootstrap, events::DesktopLifecycle};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use axlauncher_ui::{Palette, WindowOptions, kit, size};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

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

#[test]
fn library_resizes_filters_and_opens_the_selected_tile() {
    let root = tempfile::tempdir().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let startup = startup(DataDir::isolated(root.path()).unwrap(), &lifecycle);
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
    let mut window = VisualTestContext::from_window(handle, &app);
    for width in [720., 1280.] {
        window.simulate_resize(size(px(width), px(960.)));
        window.update(|w, cx| w.draw(cx).clear(cx));
        assert_library_layout(&mut window, width);
    }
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
