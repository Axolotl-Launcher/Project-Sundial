// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Page, element_bounds};
use crate::panel::RootView;
use axlauncher_ui::{AppContext, Entity, Palette, WindowOptions, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

#[test]
fn primary_pages_share_title_and_catalog_geometry() -> gpui::Result<()> {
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
    for width in [720., 899., 900., 1440.] {
        assert_page_layout(&mut window, &view, width);
    }
    window.run_until_parked();
    drop(view);
    app.quit();
    Ok(())
}

fn assert_page_layout(window: &mut VisualTestContext, view: &Entity<RootView>, width: f32) {
    window.simulate_resize(size(px(width), px(800.)));
    let sidebar = element_bounds(window, "main-sidebar");
    let mut title = None;
    let mut results = None;
    for page in [
        Page::Home,
        Page::Discover,
        Page::Instances,
        Page::Downloads,
        Page::Lab,
        Page::Accounts,
        Page::Settings,
    ] {
        // Render the real route without starting a network search.
        view.update(window, |root, cx| {
            root.page = page;
            cx.notify();
        });
        window.update(|w, cx| w.draw(cx).clear(cx));
        assert_root_trail(window, page);
        if page == Page::Home {
            // Home fills the page with its sections and draws no page title.
            assert!(window.debug_bounds("home.section.instance").is_some());
            continue;
        }
        if page == Page::Accounts {
            let stage = window.debug_bounds("model-stage").unwrap();
            let first = window.debug_bounds("skin-Alex").unwrap();
            assert!(stage.size.width > px(200.) && stage.size.height > px(350.));
            assert!(stage.right() < first.left());
            assert!(window.debug_bounds("skin-Zuri").unwrap().right() < px(width));
            // The account center opens on its stage and tabs, without a page title.
            continue;
        }
        let label = window.debug_bounds("page-title").unwrap();
        let row = window.debug_bounds("page-heading").unwrap();
        let geometry = (label.origin, label.size.height, row.right());
        assert_eq!(
            geometry,
            *title.get_or_insert(geometry),
            "{page:?} at {width}"
        );
        assert_eq!(label.left(), row.left());
        assert_eq!(row.left() - sidebar.right(), px(width) - row.right());
        if width == 1440. && matches!(page, Page::Discover | Page::Instances) {
            let top = window.debug_bounds("page-body").unwrap().top();
            assert_eq!(top, *results.get_or_insert(top));
        }
    }
}

fn assert_root_trail(window: &mut VisualTestContext, page: Page) {
    let item = window.debug_bounds("current-page").unwrap();
    let brand = window.debug_bounds("shell-title-bar-brand").unwrap();
    let drag = window.debug_bounds("shell-title-bar-drag").unwrap();
    assert_eq!(item.center().y, brand.center().y + px(1.));
    assert!(item.left() >= brand.right() && item.right() <= drag.left());
    assert!(drag.size.width >= px(54.));
    window.update(|w, cx| {
        let snapshots = axlauncher_ui::accessibility_snapshots(w);
        let id = axlauncher_ui::ElementId::from("current-page");
        let crumb = snapshots
            .iter()
            .find(|n| n.path().last() == Some(&id))
            .unwrap();
        assert_eq!(crumb.label(), Some(page.label(cx)));
    });
}

pub(super) fn title_bounds(window: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    window.update(|window, cx| window.draw(cx).clear(cx));
    window.debug_bounds("page-title").unwrap()
}
