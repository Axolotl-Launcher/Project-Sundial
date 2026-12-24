// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

#[path = "rooms/guest.rs"]
mod guest;
#[path = "rooms/terracotta.rs"]
mod terracotta;

#[test]
fn protected_retries_keep_the_password_only_until_join_succeeds() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = app.update(|cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| kit::Empty))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        let mut form = Form::new(window, cx);
        form.invite = Some(Invite::parse("frp-act.com:25566#sample", "").unwrap());
        let manual = Snapshot {
            phase: Phase::Failed,
            failure: Some(Failure::Manual),
            ..Snapshot::default()
        };
        for _ in 0..2 {
            let invite = form.join_invite().unwrap();
            assert_eq!(invite.destination(), "frp-act.com:25566");
            assert!(matches!(invite, Invite::Sakura { password: Some(pw), .. } if pw == "sample"));
            form.observe_room(&manual);
        }
        form.observe_room(&Snapshot {
            phase: Phase::Active,
            ..Snapshot::default()
        });
        assert!(form.join_invite().is_none());
    });
    app.quit();
    Ok(())
}

fn wait_for_room_setup(app: &TestAppContext, view: &Entity<RootView>) {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(8);
    while app.read(|cx| rooms::snapshot(&view.read(cx).events).phase == Phase::Preparing) {
        assert!(Instant::now() < deadline, "room recovery did not finish");
        app.run_until_parked();
        std::thread::yield_now();
    }
    app.run_until_parked();
}

fn rooms_window(
    app: &TestAppContext,
    startup: crate::Startup,
) -> gpui::Result<(VisualTestContext, Entity<RootView>)> {
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(startup, window, cx))
        })
    })?;
    wait_for_room_setup(app, &view);
    Ok((VisualTestContext::from_window(handle, app), view))
}

#[test]
fn a_room_preview_needs_no_live_account_or_network() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(720.), px(650.)));
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    assert_guest_form(&mut window);
    let bounds = window.debug_bounds("rooms-page").unwrap();
    assert!(bounds.left() > px(0.) && bounds.right() <= px(720.));
    let code = Invite::sakura_code("a.natfrp.io:25566#sample");
    view.update_in(&mut window, |v, w, cx| {
        v.rooms
            .code
            .update(cx, |s, cx| s.set_value(code.clone(), w, cx));
        assert!(v.prepare_join(w, cx).is_none());
        assert!(v.rooms.invite.is_none());
    });
    assert_guest_form(&mut window);
    assert!(window.debug_bounds("room-preview").is_none());
    view.update_in(&mut window, |v, w, cx| {
        v.change_provider(Provider::Sakura, w, cx);
        assert!(v.rooms.code.read(cx).value().is_empty());
        v.rooms
            .code
            .update(cx, |s, cx| s.set_value("bad url", w, cx));
        assert!(v.prepare_join(w, cx).is_none());
        assert_eq!(v.rooms.problem, Some(Failure::Invite));
        v.rooms.code.update(cx, |s, cx| s.set_value(code, w, cx));
        cx.notify();
    });
    assert_guest_form(&mut window);
    assert!(window.debug_bounds("room-preview").is_some());
    view.update_in(&mut window, |v, w, cx| {
        let invite = v.prepare_join(w, cx).unwrap();
        assert!(v.rooms.code.read(cx).value().is_empty());
        assert_eq!(invite.destination(), "a.natfrp.io:25566");
        assert!(matches!(invite, Invite::Sakura {password: Some(p), ..} if p == "sample"));
        assert_eq!(rooms::snapshot(&v.events).phase, Phase::Idle);
    });
    assert_guest_form(&mut window);
    assert!(window.debug_bounds("rooms-page").unwrap().right() <= px(720.));
    assert!(window.debug_bounds("room-helper-options").is_none());
    assert!(window.debug_bounds("room-password").is_none());
    view.update_in(&mut window, |v, _, cx| {
        v.rooms.problem = Some(Failure::Unreachable);
        cx.notify();
    });
    assert_guest_form(&mut window);
    app.quit();
    Ok(())
}

fn draw(window: &mut VisualTestContext) {
    window.update(|w, cx| w.draw(cx).clear(cx));
}

fn assert_guest_form(window: &mut VisualTestContext) {
    draw(window);
    let page = window.debug_bounds("rooms-page").unwrap();
    let invite = window.debug_bounds("room-invite-panel").unwrap();
    assert!(invite.left() >= page.left() && invite.right() <= page.right());
    assert_no_node_controls(window);
}

fn assert_no_node_controls(window: &mut VisualTestContext) {
    assert!(window.debug_bounds("room-advanced").is_none());
    assert!(window.debug_bounds("room-node-panel").is_none());
    assert!(window.debug_bounds("room-probe").is_none());
    assert!(window.debug_bounds("room-terracotta-panel").is_none());
    assert!(window.debug_bounds("room-sakura-panel").is_none());
    window.update(|w, _| {
        assert!(
            axlauncher_ui::accessibility_snapshots(w)
                .iter()
                .all(|n| n.role() != Some(axlauncher_ui::Role::RadioButton))
        );
    });
}

fn click(window: &mut VisualTestContext, id: &'static str) {
    window.run_until_parked();
    draw(window);
    let row = window.debug_bounds(id).unwrap();
    window.simulate_click(row.center(), gpui::Modifiers::default());
    window.run_until_parked();
    draw(window);
}

#[test]
fn sakura_discovers_worlds_until_switching_roles_or_leaving_rooms() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(720.), px(850.)));
    view.update_in(&mut window, |v, w, cx| {
        v.select_page(Page::Rooms, w, cx);
        assert!(v.rooms.discovery.is_none());
        v.rooms.provider = Provider::Sakura;
        v.change_role(Role::Host, w, cx);
    });
    draw(&mut window);
    assert!(window.debug_bounds("room-sakura-panel").is_some());
    assert!(window.debug_bounds("room-node-panel").is_none());
    assert!(app.read(|cx| view.read(cx).rooms.discovery.is_some()));
    assert!(window.debug_bounds("room-port-input").is_none());
    click(&mut window, "room-manual-port");
    assert!(window.debug_bounds("room-port-input").is_some());
    view.update_in(&mut window, |v, w, cx| {
        v.rooms
            .port
            .update(cx, |s, cx| s.replace_all("70000", w, cx));
    });
    draw(&mut window);
    assert!(window.debug_bounds("room-port-error").is_some());
    assert!(app.read(|cx| view.read(cx).rooms.discovery.is_none()));
    view.update_in(&mut window, |v, w, cx| {
        v.rooms.port.update(cx, |s, cx| s.replace_all("", w, cx));
    });
    draw(&mut window);
    assert!(window.debug_bounds("room-port-error").is_none());
    assert!(app.read(|cx| view.read(cx).rooms.discovery.is_some()));

    view.update_in(&mut window, |v, w, cx| v.change_role(Role::Guest, w, cx));
    draw(&mut window);
    assert!(app.read(|cx| view.read(cx).rooms.discovery.is_none()));
    assert!(window.debug_bounds("room-invite-panel").is_some());
    view.update_in(&mut window, |v, w, cx| v.change_role(Role::Host, w, cx));
    assert!(app.read(|cx| view.read(cx).rooms.discovery.is_some()));
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Settings, w, cx));
    assert!(app.read(|cx| view.read(cx).rooms.discovery.is_none()));
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    assert!(app.read(|cx| view.read(cx).rooms.discovery.is_some()));
    app.quit();
    Ok(())
}

struct RoomSession {
    root: Entity<RootView>,
    session: Snapshot,
}

impl axlauncher_ui::Render for RoomSession {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.root.update(cx, |v, cx| {
            v.rooms_view(&self.session, PageLayout::new(window), cx)
        })
    }
}

fn with_active_room(
    active: rooms::Active,
    check: impl FnOnce(&mut VisualTestContext),
) -> gpui::Result<()> {
    let session = Snapshot {
        phase: Phase::Active,
        active: Some(active),
        ..Snapshot::default()
    };
    with_room_session(session, check)
}

fn with_room_session(
    session: Snapshot,
    check: impl FnOnce(&mut VisualTestContext),
) -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, _) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let root =
                cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx));
            cx.new(|_| RoomSession { root, session })
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(640.), px(480.)));
    draw(&mut window);
    check(&mut window);
    app.quit();
    Ok(())
}

fn assert_copy(window: &mut VisualTestContext, button: &'static str, expected: &str) {
    click(window, button);
    let copied = window.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some(expected));
}

fn assert_guide_layout(window: &mut VisualTestContext) {
    for width in [640., 1128.] {
        window.simulate_resize(size(px(width), px(850.)));
        draw(window);
        let copy = window.debug_bounds("room-copy-address").unwrap();
        let guide = window.debug_bounds("room-join-guide").unwrap();
        assert!(guide.top() > copy.bottom());
        assert!(guide.left() >= px(0.) && guide.right() <= px(width));
        let mut bottom = guide.top();
        for step in [
            "rooms.guide-open",
            "rooms.guide-direct",
            "rooms.guide-paste",
            "rooms.guide-join",
        ] {
            let row = window.debug_bounds(step).unwrap();
            assert!(row.top() >= bottom && row.size.height > px(0.));
            assert!(row.left() >= guide.left() && row.right() <= guide.right());
            bottom = row.bottom();
        }
        assert!(bottom <= guide.bottom());
    }
}

#[test]
fn a_connected_guest_can_copy_the_address_for_minecraft() -> gpui::Result<()> {
    let active = rooms::Active::Guest {
        address: "127.0.0.1:51886".into(),
    };
    with_active_room(active, |window| {
        assert_no_node_controls(window);
        assert_guide_layout(window);
        assert_copy(window, "room-copy-address", "127.0.0.1:51886");
    })
}

#[test]
fn sakura_hosts_copy_a_single_code_including_protection() -> gpui::Result<()> {
    let invitation = "a.natfrp.io:25566#sample";
    let active = rooms::Active::Sakura {
        address: "a.natfrp.io:25566".into(),
        invitation: invitation.into(),
    };
    with_active_room(active, |window| {
        assert_no_node_controls(window);
        assert!(window.debug_bounds("room-join-guide").is_none());
        assert_copy(
            window,
            "room-copy-address",
            &Invite::sakura_code(invitation),
        );
    })
}
