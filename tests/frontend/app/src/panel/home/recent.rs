// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::panel::RootView;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit, px};
use gpui::{TestAppContext, VisualTestContext};

#[cfg(debug_assertions)]
#[test]
fn hovering_a_world_row_reveals_its_play_action() -> gpui::Result<()> {
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath};
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let instance = profile::create(data.path(DataPath::Profiles), "Hover", Game::new("1.21.1"))?;
    let save = instance.join("saves/Village");
    std::fs::create_dir_all(&save)?;
    std::fs::write(
        save.join("level.dat"),
        b"\x0a\x00\x00\x0a\x00\x04Data\x00\x00",
    )?;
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
    let rows = test.debug_bounds("home-quick-content").unwrap();
    test.simulate_event(gpui::MouseMoveEvent {
        position: rows.origin + gpui::point(px(50.), px(30.)),
        ..Default::default()
    });
    test.run_until_parked();
    test.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(
            axlauncher_ui::accessibility_snapshots(window)
                .iter()
                .any(|node| { node.path().last() == Some(&gpui::ElementId::from("quick-play")) })
        );
    });
    assert_eq!(
        view.read_with(&test, |view, _| view.page),
        crate::panel::shell::Page::Home
    );
    app.quit();
    Ok(())
}
