// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit};
use gpui::{TestAppContext, VisualTestContext};

#[cfg(debug_assertions)]
#[test]
fn home_has_one_switcher_and_no_sidebar_downloads() -> gpui::Result<()> {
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
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(axlauncher_ui::size(px(1512.), px(1050.)));
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
    assert!(test.debug_bounds("account-capsule").is_none());
    let info = test.debug_bounds("home.section.info").unwrap();
    test.simulate_click(info.center(), gpui::Modifiers::default());
    test.run_until_parked();
    test.update(|w, cx| {
        w.draw(cx).clear(cx);
        let g = Geometry::new(w);
        assert_eq!(view.read(cx).home_section(g), Section::Info);
        let nodes = axlauncher_ui::accessibility_snapshots(w);
        assert!(!nodes.iter().any(
            |n| n.path().last() == Some(&axlauncher_ui::ElementId::from("navigate-downloads"))
        ));
    });
    app.quit();
    Ok(())
}
