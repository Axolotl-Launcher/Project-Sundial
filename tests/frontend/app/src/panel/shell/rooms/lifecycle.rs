// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn room_projection_is_ready_without_accounts_and_survives_repeated_visits() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let mut startup = crate::Startup::from_snapshot(snapshot);
    startup.loaded.paths = None;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, startup)?;
    let input = app.read(|cx| {
        let v = view.read(cx);
        assert!(v.accounts.read(cx).desktop().is_none());
        assert_eq!(v.rooms.read(cx).subscriptions.len(), 1);
        assert_eq!(rooms::snapshot(&v.events).phase, Phase::Idle);
        v.rooms.read(cx).code.entity_id()
    });
    for page in [Page::Rooms, Page::Home, Page::Rooms] {
        view.update_in(&mut window, |v, w, cx| v.select_page(page, w, cx));
        draw(&mut window);
        app.read(|cx| {
            let v = view.read(cx);
            assert_eq!(v.rooms.read(cx).subscriptions.len(), 1);
            assert_eq!(v.rooms.read(cx).code.entity_id(), input);
            assert!(v.rooms.read(cx).discovery.is_none());
        });
    }
    app.quit();
    Ok(())
}

#[test]
fn connections_return_restores_the_same_draft() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(1000.), px(850.)));
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    let panel = app.read(|cx| view.read(cx).rooms.clone());
    panel.update_in(&mut window, |panel, w, cx| {
        panel.change_role(Role::Host, w, cx);
        cx.emit(ManageConnections);
    });
    window.run_until_parked();
    draw(&mut window);
    assert!(app.read(|cx| view.read(cx).page == Page::Settings));
    assert!(app.read(|cx| panel.read(cx).discovery.is_none()));
    click(&mut window, "room-return");
    assert!(app.read(|cx| view.read(cx).page == Page::Rooms));
    assert!(app.read(|cx| panel.read(cx).discovery.is_some()));
    assert!(window.debug_bounds("room-terracotta-panel").is_some());
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Settings, w, cx));
    draw(&mut window);
    assert!(window.debug_bounds("room-return").is_none());
    app.quit();
    Ok(())
}

#[test]
fn closing_a_polling_window_releases_its_panel_only() -> gpui::Result<()> {
    use axlauncher_core::desktop::bootstrap;
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data.clone()))?;
    let app = TestAppContext::single();
    let events = snapshot.events.clone();
    let (mut first, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let (loaded, settings) = bootstrap::load_startup_with_events(data, &events);
    let (_second, sibling) = rooms_window(
        &app,
        crate::Startup {
            palette: Palette::Dark,
            mode: axlauncher_mode::ModeSource::default(),
            instances: Vec::new(),
            loaded,
            settings,
            modpacks: bootstrap::modpack_client(&events),
            content: bootstrap::content_client(&events),
            events,
        },
    )?;
    view.update_in(&mut first, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    let panel = app.read(|cx| view.read(cx).rooms.clone());
    panel.update_in(&mut first, |panel, w, cx| {
        panel.change_role(Role::Host, w, cx)
    });
    app.read(|cx| {
        assert_eq!(panel.read(cx).subscriptions.len(), 1);
        assert!(panel.read(cx).discovery.is_some());
        assert_ne!(panel.entity_id(), sibling.read(cx).rooms.entity_id());
        assert!(!sibling.read(cx).rooms.read(cx).visible);
    });
    let weak = panel.downgrade();
    drop(panel);
    drop(view);
    first.update(|window, _| window.remove_window());
    drop(first);
    app.run_until_parked();
    assert!(weak.upgrade().is_none());
    assert_eq!(
        app.read(|cx| sibling.read(cx).rooms.read(cx).subscriptions.len()),
        1
    );
    app.quit();
    Ok(())
}
