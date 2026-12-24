// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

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
        form.invite = Some(Invite::parse("a.natfrp.io:25566#sample", "").unwrap());
        let manual = Snapshot {
            phase: Phase::Failed,
            failure: Some(Failure::Manual),
            ..Snapshot::default()
        };
        for _ in 0..2 {
            let invite = form.join_invite().unwrap();
            assert_eq!(invite.destination(), "a.natfrp.io:25566");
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

#[test]
fn a_room_preview_needs_no_live_account_or_network() -> gpui::Result<()> {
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
    window.simulate_resize(size(px(720.), px(650.)));
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    window.update(|w, cx| w.draw(cx).clear(cx));
    let bounds = window.debug_bounds("rooms-page").unwrap();
    assert!(bounds.left() > px(0.) && bounds.right() <= px(720.));
    assert!(window.debug_bounds("room-password").is_none());
    view.update_in(&mut window, |v, w, cx| {
        v.rooms
            .code
            .update(cx, |s, cx| s.set_value("a.natfrp.io:25566", w, cx));
    });
    draw(&mut window);
    assert!(window.debug_bounds("room-password").is_some());
    assert!(window.debug_bounds("room-node-panel").is_none());
    view.update_in(&mut window, |v, w, cx| {
        v.rooms
            .password
            .update(cx, |s, cx| s.set_value("previous", w, cx));
    });
    view.update_in(&mut window, |v, w, cx| {
        v.rooms.role = Role::Guest;
        v.rooms.code.update(cx, |s, cx| {
            s.set_value("bad url", w, cx);
            cx.emit(InputEvent::Change);
        });
    });
    view.update_in(&mut window, |v, w, cx| {
        assert!(v.rooms.password.read(cx).value().is_empty());
        v.parse_invite(w, cx);
        assert_eq!(v.rooms.problem, Some(Failure::Invite));
        v.rooms
            .code
            .update(cx, |s, cx| s.set_value("a.natfrp.io:25566#sample", w, cx));
        v.parse_invite(w, cx);
        assert!(v.rooms.code.read(cx).value().is_empty());
        assert_eq!(
            v.rooms.invite.as_ref().unwrap().destination(),
            "a.natfrp.io:25566"
        );
        assert_eq!(rooms::snapshot(&v.events).phase, Phase::Idle);
    });
    window.update(|w, cx| w.draw(cx).clear(cx));
    assert!(window.debug_bounds("rooms-page").unwrap().right() <= px(720.));
    assert!(window.debug_bounds("room-helper-options").is_none());
    assert!(window.debug_bounds("room-password").is_none());
    app.quit();
    Ok(())
}

fn draw(window: &mut VisualTestContext) {
    window.update(|w, cx| w.draw(cx).clear(cx));
}

fn selected_node(window: &mut VisualTestContext) -> String {
    window.update(|w, _| {
        let buttons = axlauncher_ui::accessibility_snapshots(w);
        let nodes: Vec<_> = buttons
            .iter()
            .filter(|n| n.role() == Some(axlauncher_ui::Role::RadioButton))
            .collect();
        assert_eq!(nodes.len(), Node::CATALOG.len() + 1);
        let checked: Vec<_> = nodes.iter().filter(|n| n.checked() == Some(true)).collect();
        assert_eq!(checked.len(), 1);
        checked[0].label().unwrap().into()
    })
}

fn click_node(window: &mut VisualTestContext, id: &'static str) {
    let row = window.debug_bounds(id).unwrap();
    window.simulate_click(row.center(), gpui::Modifiers::default());
    draw(window);
}

fn assert_wide_layout(window: &mut VisualTestContext) {
    let invite = window.debug_bounds("room-invite-panel").unwrap();
    let panel = window.debug_bounds("room-node-panel").unwrap();
    assert_eq!(invite.top(), panel.top());
    assert!(panel.left() > invite.right());
    let edge = window.debug_bounds("room-result-et1").unwrap().right();
    let results = [
        "room-result-et1",
        "room-result-et2",
        "room-result-zk1",
        "room-result-zk2",
        "room-result-chino",
    ];
    for selector in results {
        let status = window.debug_bounds(selector).unwrap();
        assert_eq!(status.right(), edge);
        assert!(status.right() < panel.right());
    }
}

#[test]
fn node_selection_survives_preview_and_a_failed_join() -> gpui::Result<()> {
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
    window.simulate_resize(size(px(1128.), px(850.)));
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    draw(&mut window);
    let auto = selected_node(&mut window);
    assert_eq!(auto, window.update(|_, cx| tr(cx, "rooms.auto")));
    assert_wide_layout(&mut window);
    for node in Node::CATALOG {
        click_node(&mut window, node.id);
        assert!(selected_node(&mut window).contains(node.id));
        assert_eq!(app.read(|cx| view.read(cx).rooms.chosen_node()), Some(node));
    }
    click_node(&mut window, "et1");
    view.update_in(&mut window, |v, w, cx| {
        v.rooms
            .code
            .update(cx, |s, cx| s.set_value("et2#U/YNZE-U61D-2206-HXRG", w, cx));
        v.parse_invite(w, cx);
        assert!(v.rooms.join_invite().is_some());
        assert!(v.rooms.terra.is_none());
        check_retry(&mut v.rooms);
        cx.notify();
    });
    draw(&mut window);
    assert_eq!(
        window.debug_bounds("room-helper-options").is_some(),
        cfg!(all(windows, target_arch = "x86_64"))
    );
    assert!(selected_node(&mut window).contains("et1"));
    click_node(&mut window, "auto");
    assert_eq!(selected_node(&mut window), auto);
    view.update_in(&mut window, |v, _, _| {
        assert!(v.rooms.problem.is_none());
        assert!(v.rooms.chosen_node().is_none());
        assert!(v.rooms.join_invite().is_some());
        v.rooms.observe_room(&Snapshot {
            phase: Phase::Active,
            ..Snapshot::default()
        });
        assert!(v.rooms.invite.is_none());
    });
    app.quit();
    Ok(())
}

fn check_retry(form: &mut Form) {
    for error in [Failure::Download, Failure::Node] {
        form.observe_room(&Snapshot {
            phase: Phase::Failed,
            failure: Some(error),
            ..Snapshot::default()
        });
        assert!(form.invite.is_some());
        assert_eq!(form.chosen_node(), Node::lookup("et1"));
    }
}

fn focus_next_node(w: &mut Window, cx: &mut App) -> bool {
    w.focus_next(cx);
    w.draw(cx).clear(cx);
    axlauncher_ui::accessibility_snapshots(w).iter().any(|n| {
        n.role() == Some(axlauncher_ui::Role::RadioButton)
            && n.label().is_some_and(|label| label.contains("zk1"))
            && n.focused() == Some(true)
    })
}

#[test]
fn narrow_rooms_stack_panels_and_keep_the_keyboard_choice_visible() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Light.install(cx);
        axlauncher_ui::set_interface_locale("zh-TW", cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(640.), px(1240.)));
    view.update_in(&mut window, |v, w, cx| {
        v.select_page(Page::Rooms, w, cx);
        v.rooms
            .code
            .update(cx, |s, cx| s.set_value("et1#U/YNZE-U61D-2206-HXRG", w, cx));
        v.parse_invite(w, cx);
    });
    draw(&mut window);
    let invite = window.debug_bounds("room-invite-panel").unwrap();
    let panel = window.debug_bounds("room-node-panel").unwrap();
    assert_eq!(invite.left(), panel.left());
    assert_eq!(invite.right(), panel.right());
    assert!(panel.top() > invite.bottom());
    assert!(panel.right() <= px(640.));
    assert!(selected_node(&mut window).contains("et1"));
    click_node(&mut window, "et2");
    let found = (0..40).any(|_| window.update(focus_next_node));
    assert!(found, "Tab should reach a public node");
    window.simulate_keystrokes("space");
    window.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    draw(&mut window);
    assert!(selected_node(&mut window).contains("zk1"));
    app.quit();
    Ok(())
}
