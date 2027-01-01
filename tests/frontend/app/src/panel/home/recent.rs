// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(debug_assertions)]

use super::super::tests::home_window;
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use axlauncher_ui::px;
use gpui::{TestAppContext, VisualTestContext};

fn create_world(instance: &std::path::Path, name: &str) -> std::io::Result<()> {
    let save = instance.join("saves").join(name);
    std::fs::create_dir_all(&save)?;
    std::fs::write(
        save.join("level.dat"),
        b"\x0a\x00\x00\x0a\x00\x04Data\x00\x00",
    )
}

#[test]
fn hovering_a_world_row_reveals_its_play_action() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let instance = profile::create(data.path(DataPath::Profiles), "Hover", Game::new("1.21.1"))?;
    create_world(&instance, "Village")?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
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

#[test]
fn world_rows_pass_the_wheel_to_home_at_the_edge_or_when_the_list_fits() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let profiles = data.path(DataPath::Profiles);
    let instance = profile::create(profiles, "Game", Game::new("1.21.1"))?;
    for name in ["One", "Two", "Three", "Four", "Five"] {
        create_world(&instance, name)?;
    }
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut test, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let draw = |test: &mut VisualTestContext| {
        test.run_until_parked();
        test.update(|w, cx| w.draw(cx).clear(cx));
    };
    test.simulate_resize(axlauncher_ui::size(px(720.), px(560.)));
    draw(&mut test);
    let rows = test.debug_bounds("home-quick-content").unwrap();
    let position = rows.origin + gpui::point(px(50.), px(30.));
    let wheel = |position, delta| gpui::ScrollEvent {
        position,
        delta,
        ..Default::default()
    };
    let down = gpui::ScrollDelta::Lines(gpui::point(0., -3.));
    for delta in [
        down,
        gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-500.))),
    ] {
        test.simulate_event(wheel(position, delta));
        draw(&mut test);
        assert_eq!(view.read_with(&test, |v, _| v.home.scroll.offset()), px(0.));
        assert!(test.debug_bounds("home-quick-content").unwrap().top() < rows.top());
    }
    test.simulate_event(wheel(position, down));
    draw(&mut test);
    assert!(view.read_with(&test, |v, _| v.home.scroll.offset()) > px(0.));
    view.update(&mut test, |v, _| v.home.scroll.reset());
    test.simulate_resize(axlauncher_ui::size(px(1250.), px(1050.)));
    draw(&mut test);
    assert_eq!(view.read_with(&test, |v, _| v.home.scroll.offset()), px(0.));
    let position = test.debug_bounds("home-quick-content").unwrap().center();
    test.simulate_event(wheel(position, down));
    draw(&mut test);
    assert!(view.read_with(&test, |v, _| v.home.scroll.offset()) > px(0.));
    app.quit();
    Ok(())
}
