// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::panel::RootView;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit, px};
use gpui::{TestAppContext, VisualTestContext};

#[cfg(debug_assertions)]
#[test]
fn hovering_a_recent_row_does_not_panic() -> gpui::Result<()> {
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    profile::create(data.path(DataPath::Profiles), "Hover", Game::new("1.21.1"))?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(axlauncher_ui::size(px(1250.), px(1050.)));
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
    let rows = test.debug_bounds("home-recent-content").unwrap();
    test.simulate_event(gpui::MouseMoveEvent {
        position: rows.center(),
        ..Default::default()
    });
    test.run_until_parked();
    test.update(|w, cx| w.draw(cx).clear(cx));
    assert_eq!(
        view.read_with(&test, |view, _| view.page),
        crate::panel::shell::Page::Home
    );
    app.quit();
    Ok(())
}
