// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const ORIGINAL: &str = "et2#U/YNZE-U61D-2206-HXRG";
const REPLACEMENT: &str = "et1#U/0000-0000-0000-0000";

#[test]
fn terracotta_connection_retries_show_progress_and_allow_cancellation() -> gpui::Result<()> {
    let session = Snapshot {
        phase: Phase::Retrying(1),
        ..Snapshot::default()
    };
    with_room_session(session, |window| {
        assert_no_node_controls(window);
        assert!(window.debug_bounds("room-invite-panel").is_none());
        let progress = window.debug_bounds("room-progress").unwrap();
        let cancel = window.debug_bounds("room-cancel").unwrap();
        assert!(progress.right() <= cancel.left());
        window.update(assert_retry_progress);
        click(window, "room-cancel");
    })
}

fn assert_retry_progress(w: &mut Window, cx: &mut App) {
    let max = rooms::MAX_JOIN_RETRIES;
    for attempt in [1, max] {
        assert!(RoomsPanel::retry_message(attempt, cx).contains(&format!("{attempt}/{max}")));
    }
    assert!(
        axlauncher_ui::accessibility_snapshots(w)
            .iter()
            .any(|node| {
                node.role() == Some(axlauncher_ui::Role::Button)
                    && node.label() == Some(tr(cx, "rooms.cancel"))
                    && node.disabled() != Some(true)
            })
    );
}

fn assert_join_invite(invite: Option<Invite>, expected: &str) {
    let Some(Invite::Terracotta {
        code,
        suggestion: Some(node),
        ..
    }) = invite
    else {
        panic!("missing the host's Terracotta node");
    };
    assert_eq!(format!("{}#{code}", node.id), expected);
}

fn fail_join(window: &mut VisualTestContext, view: &Entity<RootView>, error: Failure) {
    view.read_with(window, |v, _| v.rooms.clone())
        .update_in(window, |v, _, cx| {
            assert_join_invite(v.prepare_join(cx), ORIGINAL);
            assert!(v.terra.is_none());
            v.observe_room(
                &Snapshot {
                    phase: Phase::Failed,
                    failure: Some(error),
                    ..Snapshot::default()
                },
                cx,
            );
            assert_eq!(v.code.read(cx).value().as_ref(), ORIGINAL);
            cx.notify();
        });
    assert_guest_form(window);
    assert!(window.debug_bounds("room-error").is_some());
    let invite = window.debug_bounds("room-invite-panel").unwrap();
    let join = window.debug_bounds("room-confirm-join").unwrap();
    assert!(join.left() >= invite.left() && join.right() <= invite.right());
    assert_eq!(
        window.debug_bounds("room-helper-options").is_some(),
        cfg!(all(windows, target_arch = "x86_64"))
    );
}

fn guest_join_flow(app: &TestAppContext, window: &mut VisualTestContext, view: &Entity<RootView>) {
    view.update_in(window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    let panel = app.read(|cx| view.read(cx).rooms.clone());
    panel.update_in(window, |v, w, cx| {
        v.code.update(cx, |s, cx| s.set_value(ORIGINAL, w, cx));
    });
    assert_guest_form(window);
    for error in [Failure::Unreachable, Failure::Node, Failure::Download] {
        fail_join(window, view, error);
    }

    let field = view.read_with(window, |v, cx| {
        v.rooms.read(cx).code.read(cx).input_bounds()
    });
    window.simulate_click(field.center(), gpui::Modifiers::default());
    panel.update_in(window, |v, w, cx| {
        v.code.update(cx, |s, cx| s.select_all(w, cx));
    });
    window.simulate_input("x");
    assert_guest_form(window);
    assert!(window.debug_bounds("room-error").is_none());
    assert!(window.debug_bounds("room-preview").is_none());
    panel.update_in(window, |v, w, cx| {
        assert!(v.problem.is_none());
        assert!(v.prepare_join(cx).is_none());
        assert_eq!(v.problem, Some(Failure::Invite));
        v.code.update(cx, |s, cx| s.replace_all(REPLACEMENT, w, cx));
    });
    assert_guest_form(window);
    assert!(window.debug_bounds("room-error").is_none());
    assert!(window.debug_bounds("room-preview").is_some());
    panel.update_in(window, |v, _, cx| {
        assert_join_invite(v.prepare_join(cx), REPLACEMENT);
    });
    assert_success_clears_code(app, view);
}

fn assert_success_clears_code(app: &TestAppContext, view: &Entity<RootView>) {
    app.update(|cx| {
        view.read(cx).rooms.clone().update(cx, |v, cx| {
            v.observe_room(
                &Snapshot {
                    phase: Phase::Active,
                    ..Snapshot::default()
                },
                cx,
            );
            assert!(v.code.read(cx).value().is_empty());
        })
    });
}

fn assert_sakura_retry(
    window: &mut VisualTestContext,
    view: &Entity<RootView>,
    code: &str,
    error: Failure,
) {
    view.read_with(window, |v, _| v.rooms.clone())
        .update_in(window, |v, _, cx| {
            let invite = v.prepare_join(cx).unwrap();
            assert_eq!(invite.destination(), "frp-act.com:25566");
            assert!(matches!(invite, Invite::Sakura { password: Some(pw), .. } if pw == "sample"));
            v.observe_room(
                &Snapshot {
                    phase: Phase::Failed,
                    failure: Some(error),
                    ..Snapshot::default()
                },
                cx,
            );
            cx.notify();
        });
    assert_guest_form(window);
    assert!(window.debug_bounds("room-error").is_some());
    assert!(window.debug_bounds("room-preview").is_some());
    let panel = window.debug_bounds("room-invite-panel").unwrap();
    window.update(|w, cx| {
        let field = view.read(cx).rooms.read(cx).code.read(cx);
        assert!(field.presentation().is_masked() && field.is_editable());
        assert!(panel.contains(&field.input_bounds().center()));
        assert_eq!(field.value().as_ref(), code);
        let controls = axlauncher_ui::accessibility_snapshots(w);
        let mut actions = controls.iter().filter(|item| {
            item.role() == Some(axlauncher_ui::Role::Button)
                && panel.contains(&item.bounds().center())
        });
        let join = actions.next().unwrap();
        assert_eq!(join.label(), Some(tr(cx, "rooms.join")));
        assert_ne!(join.disabled(), Some(true));
        assert!(actions.next().is_none());
    });
}

#[test]
fn sakura_failures_keep_one_editable_masked_code_and_retry_without_a_browser() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(640.), px(760.)));
    let code = Invite::sakura_code("frp-act.com:25566#sample");
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    let panel = app.read(|cx| view.read(cx).rooms.clone());
    panel.update_in(&mut window, |v, w, cx| {
        v.change_provider(Provider::Sakura, w, cx);
        v.code.update(cx, |s, cx| s.set_value(code.clone(), w, cx));
    });
    for error in [
        Failure::Untrusted,
        Failure::Password,
        Failure::Unreachable,
        Failure::Manual,
    ] {
        assert_sakura_retry(&mut window, &view, &code, error);
    }
    panel.update_in(&mut window, |v, w, cx| {
        v.code.update(cx, |s, cx| s.replace_all("bad code", w, cx));
    });
    assert_guest_form(&mut window);
    assert!(window.debug_bounds("room-error").is_none());
    click(&mut window, "room-confirm-join");
    assert_eq!(app.read(|cx| panel.read(cx).problem), Some(Failure::Invite));
    panel.update_in(&mut window, |v, w, cx| {
        let next = Invite::sakura_code(
            "frp-way.com:31415#new#AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
        );
        v.code.update(cx, |s, cx| s.replace_all(next, w, cx));
    });
    assert_guest_form(&mut window);
    assert!(window.debug_bounds("room-error").is_none());
    panel.update_in(&mut window, |v, _, cx| {
        let invite = v.prepare_join(cx).unwrap();
        assert_eq!(invite.destination(), "frp-way.com:31415");
        assert!(
            matches!(invite, Invite::Sakura { password: Some(pw), pin: Some(_), .. } if pw == "new")
        );
    });
    assert_success_clears_code(&app, &view);
    assert!(app.opened_url().is_none());
    app.quit();
    Ok(())
}

#[test]
fn wide_guest_retries_keep_the_hosts_node_without_offering_a_picker() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(1128.), px(850.)));
    guest_join_flow(&app, &mut window, &view);
    app.quit();
    Ok(())
}

#[test]
fn narrow_guest_retries_keep_the_hosts_node_without_offering_a_picker() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        axlauncher_ui::set_interface_locale("zh-CN", cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    wait_for_room_setup(&app, &view);
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(640.), px(850.)));
    guest_join_flow(&app, &mut window, &view);
    app.quit();
    Ok(())
}
