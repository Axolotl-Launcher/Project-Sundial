// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Page, RootView};
use axlauncher_core::desktop::content_catalog::Provider;
use axlauncher_ui::{AppContext, Palette, WindowOptions, accessibility_snapshots, kit, px, size};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

#[test]
fn project_header_remains_navigable_during_the_first_lookup() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(720.), px(620.)));
    let discover = view.update(&mut window, |root, cx| {
        root.page = Page::Discover;
        cx.notify();
        root.discover.clone()
    });
    window.update(|window, cx| {
        discover.update(cx, |discover, cx| {
            discover.open_project(Provider::Modrinth, "project".into(), None, window, cx);
        })
    });
    let back = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        accessibility_snapshots(window)
            .into_iter()
            .find(|node| node.label() == Some(crate::i18n::tr(cx, "discover.back-to-results")))
            .unwrap()
            .bounds()
    });
    assert!(back.bottom() <= px(44.) && back.size.width > px(0.));
    window.simulate_click(back.center(), Modifiers::default());
    window.update(|window, cx| window.draw(cx).clear(cx));
    assert!(window.debug_bounds("page-breadcrumbs").is_none());
    assert_eq!(app.read(|cx| view.read(cx).page), Page::Discover);
    app.quit();
    Ok(())
}
