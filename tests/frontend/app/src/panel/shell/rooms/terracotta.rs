// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Role as ControlRole, accessibility_snapshots};

fn click_control(window: &mut VisualTestContext, role: ControlRole, text: &str) {
    window.run_until_parked();
    let control = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        accessibility_snapshots(w)
            .into_iter()
            .find(|item| item.role() == Some(role) && item.label() == Some(text))
            .expect("the requested room control is visible")
            .bounds()
    });
    window.simulate_click(control.center(), gpui::Modifiers::default());
    window.run_until_parked();
    draw(window);
}

fn choose_provider(window: &mut VisualTestContext, name: &str) {
    click(window, "room-provider");
    click_control(window, ControlRole::MenuItem, name);
}

fn assert_port_confirmation(window: &mut VisualTestContext, enabled: bool) {
    let confirm = window.debug_bounds("room-confirm-port").unwrap();
    window.update(|w, _| {
        let controls = accessibility_snapshots(w);
        let button = controls
            .iter()
            .find(|item| {
                item.role() == Some(ControlRole::Button)
                    && item.bounds().contains(&confirm.center())
            })
            .expect("the port confirmation button is visible");
        assert_eq!(button.disabled() != Some(true), enabled);
    });
}

fn assert_port_state(
    window: &mut VisualTestContext,
    view: &Entity<RootView>,
    confirmed: Option<u16>,
    discovering: bool,
) {
    view.read_with(window, |v, cx| {
        assert_eq!(
            v.rooms.read(cx).confirmed_port.map(|port| port.get()),
            confirmed
        );
        assert_eq!(v.rooms.read(cx).discovery.is_some(), discovering);
        if let Some(port) = confirmed {
            assert!(v.rooms.read(cx).manual_port);
            assert_eq!(
                v.rooms.read(cx).port.read(cx).value().as_ref(),
                port.to_string()
            );
        }
    });
}

fn type_port(window: &mut VisualTestContext, view: &Entity<RootView>, digits: &str) {
    click(window, "room-port-input");
    view.read_with(window, |v, _| v.rooms.clone())
        .update_in(window, |v, w, cx| {
            v.port.update(cx, |input, cx| input.select_all(w, cx));
        });
    window.simulate_input(digits);
    draw(window);
    assert_port_state(window, view, None, false);
}

#[test]
fn manual_lan_ports_require_confirmation_and_survive_provider_changes() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(640.), px(850.)));
    view.update_in(&mut window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    let host = window.update(|_, cx| tr(cx, "rooms.host"));
    click_control(&mut window, ControlRole::Tab, host);
    assert_port_state(&mut window, &view, None, true);
    click(&mut window, "room-manual-port");
    assert_port_confirmation(&mut window, false);
    click(&mut window, "room-confirm-port");
    assert_port_state(&mut window, &view, None, true);

    type_port(&mut window, &view, "70000");
    assert_port_confirmation(&mut window, false);
    window.simulate_keystrokes("enter");
    assert_port_state(&mut window, &view, None, false);
    assert!(window.debug_bounds("room-port-error").is_some());

    type_port(&mut window, &view, "25565");
    assert_port_confirmation(&mut window, true);
    click(&mut window, "room-confirm-port");
    assert_port_state(&mut window, &view, Some(25565), true);
    choose_provider(&mut window, "SakuraFrp");
    assert!(window.debug_bounds("room-sakura-panel").is_some());
    assert_port_state(&mut window, &view, Some(25565), true);

    type_port(&mut window, &view, "31415");
    assert_port_confirmation(&mut window, true);
    window.simulate_keystrokes("enter");
    assert_port_state(&mut window, &view, Some(31415), true);
    choose_provider(&mut window, "Terracotta");
    assert!(window.debug_bounds("room-terracotta-panel").is_some());
    assert_port_state(&mut window, &view, Some(31415), true);
    view.read_with(&window, |v, _| v.rooms.clone())
        .update_in(&mut window, |v, w, cx| {
            v.port.update(cx, |s, cx| s.replace_all("", w, cx));
        });
    assert_port_state(&mut window, &view, None, true);
    click(&mut window, "room-manual-port");
    assert!(window.debug_bounds("room-port-input").is_none());
    assert!(window.debug_bounds("room-confirm-port").is_none());
    assert_port_state(&mut window, &view, None, true);
    app.quit();
    Ok(())
}

fn assert_provider_mark(window: &mut VisualTestContext) {
    let trigger = window.debug_bounds("room-provider").unwrap();
    let mark = window.debug_bounds("room-provider-mark").unwrap();
    let name = window.debug_bounds("room-provider-name").unwrap();
    assert!(trigger.contains(&mark.center()));
    assert!(trigger.contains(&name.center()));
    assert!(mark.center().x < name.center().x);
}

fn assert_credit_below(window: &mut VisualTestContext, selector: &'static str) {
    let page = window.debug_bounds("rooms-page").unwrap();
    let panel = window.debug_bounds(selector).unwrap();
    let credit = window.debug_bounds("room-terracotta-credit").unwrap();
    assert!(credit.size.height > px(0.) && credit.size.width > px(0.));
    assert!(credit.left() >= page.left() && credit.right() <= page.right());
    assert!(
        credit.top() >= panel.bottom(),
        "{selector} {panel:?} overlaps the footer {credit:?} in {page:?}"
    );
    assert!(credit.bottom() <= page.bottom());
    assert!(page.bottom() - credit.bottom() <= px(40.));
}

fn assert_provider_layout(window: &mut VisualTestContext, selector: &'static str) {
    let world = window.debug_bounds("room-world-panel").unwrap();
    let panel = window.debug_bounds(selector).unwrap();
    assert!(world.bottom() < panel.top());
    assert_eq!(world.left(), panel.left());
    assert_eq!(world.right(), panel.right());
    if cfg!(all(windows, target_arch = "x86_64")) && selector == "room-sakura-panel" {
        let account = window.debug_bounds("room-sakura-account").unwrap();
        assert!(account.top() >= panel.top() && account.bottom() <= panel.bottom());
        assert!(panel.size.height - account.size.height <= px(40.));
    }
}

fn assert_automatic_label(window: &mut VisualTestContext) {
    let toggle = window.debug_bounds("room-advanced").unwrap();
    window.update(|w, cx| {
        let controls = accessibility_snapshots(w);
        let label = controls
            .iter()
            .find(|item| {
                item.role() == Some(ControlRole::Button) && item.bounds().contains(&toggle.center())
            })
            .and_then(|item| item.label())
            .expect("the collapsed node selector has an accessible label");
        assert!(label.contains(tr(cx, "rooms.node-selection")), "{label}");
        assert!(label.contains(tr(cx, "rooms.auto")), "{label}");
    });
}

fn selected_node(window: &mut VisualTestContext) -> String {
    window.update(|w, _| {
        let controls = accessibility_snapshots(w);
        let options: Vec<_> = controls
            .iter()
            .filter(|item| item.role() == Some(ControlRole::RadioButton))
            .collect();
        assert_eq!(options.len(), Node::CATALOG.len() + 1);
        let mut checked = options.iter().filter(|item| item.checked() == Some(true));
        let label = checked.next().unwrap().label().unwrap();
        assert!(checked.next().is_none());
        label.to_owned()
    })
}

pub(super) fn open_host(window: &mut VisualTestContext, view: &Entity<RootView>) {
    view.update_in(window, |v, w, cx| v.select_page(Page::Rooms, w, cx));
    assert_guest_form(window);
    assert_provider_mark(window);
    assert_credit_below(window, "room-invite-panel");
    let host = window.update(|_, cx| tr(cx, "rooms.host"));
    click_control(window, ControlRole::Tab, host);
    assert!(view.read_with(window, |v, cx| v.rooms.read(cx).provider
        == Provider::Terracotta));
    assert!(view.read_with(window, |v, cx| v.rooms.read(cx).candidate.is_none()));
    expand_nodes(window);
}

fn expand_nodes(window: &mut VisualTestContext) {
    assert_provider_mark(window);
    assert_provider_layout(window, "room-terracotta-panel");
    assert_credit_below(window, "room-terracotta-panel");
    assert!(window.debug_bounds("room-sakura-panel").is_none());
    assert!(window.debug_bounds("room-node-panel").is_none());
    assert!(window.debug_bounds("room-probe").is_none());
    assert!(window.debug_bounds("auto").is_none());
    assert_automatic_label(window);
    click(window, "room-advanced");
    draw(window);
    assert_provider_layout(window, "room-terracotta-panel");
    assert_credit_below(window, "room-terracotta-panel");
    let nodes = window.debug_bounds("room-node-panel").unwrap();
    let host = window.debug_bounds("room-terracotta-panel").unwrap();
    let toggle = window.debug_bounds("room-advanced").unwrap();
    let create = window.debug_bounds("room-create-terracotta").unwrap();
    assert!(nodes.top() >= toggle.bottom().max(create.bottom()));
    assert!(nodes.bottom() < host.bottom());
    assert_eq!(nodes.left(), toggle.left());
    assert_eq!(nodes.right(), create.right());
    assert!(window.debug_bounds("room-probe").is_some());
    assert_eq!(
        selected_node(window),
        window.update(|_, cx| tr(cx, "rooms.auto"))
    );
}

fn switch_providers(window: &mut VisualTestContext, view: &Entity<RootView>) {
    choose_provider(window, "SakuraFrp");
    assert!(view.read_with(window, |v, cx| v.rooms.read(cx).provider
        == Provider::Sakura));
    assert_provider_mark(window);
    assert_provider_layout(window, "room-sakura-panel");
    assert!(window.debug_bounds("room-terracotta-credit").is_none());
    assert!(window.debug_bounds("room-terracotta-panel").is_none());
    assert!(window.debug_bounds("room-node-panel").is_none());
    assert!(window.debug_bounds("room-probe").is_none());
    choose_provider(window, "Terracotta");
    assert!(view.read_with(window, |v, cx| v.rooms.read(cx).provider
        == Provider::Terracotta));
    expand_nodes(window);
}

fn switch_to_guest(window: &mut VisualTestContext) {
    let guest = window.update(|_, cx| tr(cx, "rooms.guest"));
    click_control(window, ControlRole::Tab, guest);
    assert_guest_form(window);
    assert_credit_below(window, "room-invite-panel");
    choose_provider(window, "SakuraFrp");
    assert_guest_form(window);
    assert_provider_mark(window);
    assert!(window.debug_bounds("room-terracotta-credit").is_none());
}

#[test]
fn wide_hosts_can_choose_any_node_or_switch_to_sakura() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(1128.), px(1000.)));
    open_host(&mut window, &view);
    let nodes = window.debug_bounds("room-node-panel").unwrap();
    assert!(nodes.right() <= px(1128.));
    let auto = selected_node(&mut window);
    for node in Node::CATALOG {
        click(&mut window, node.id);
        assert!(selected_node(&mut window).contains(node.id));
        assert_eq!(
            app.read(|cx| view.read(cx).rooms.read(cx).candidate),
            Some(node)
        );
    }
    click(&mut window, "auto");
    assert_eq!(selected_node(&mut window), auto);
    assert!(app.read(|cx| view.read(cx).rooms.read(cx).candidate.is_none()));
    switch_providers(&mut window, &view);
    click(&mut window, "et1");
    switch_to_guest(&mut window);
    app.quit();
    Ok(())
}

fn focus_next_node(w: &mut Window, cx: &mut App) -> bool {
    w.focus_next(cx);
    w.draw(cx).clear(cx);
    accessibility_snapshots(w)
        .iter()
        .any(|item| item.role() == Some(ControlRole::RadioButton) && item.focused() == Some(true))
}

#[test]
fn narrow_hosts_can_choose_a_node_with_the_keyboard() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = rooms_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(640.), px(1240.)));
    open_host(&mut window, &view);
    switch_providers(&mut window, &view);
    let nodes = window.debug_bounds("room-node-panel").unwrap();
    assert!(nodes.right() <= px(640.));
    click(&mut window, "et2");
    let focused = (0..40).any(|_| window.update(focus_next_node));
    assert!(focused, "Tab should enter the node radio group");
    for _ in 0..=Node::CATALOG.len() {
        if selected_node(&mut window).contains("zk1") {
            break;
        }
        window.simulate_keystrokes("down");
        draw(&mut window);
    }
    assert!(selected_node(&mut window).contains("zk1"));
    assert_eq!(
        app.read(|cx| view.read(cx).rooms.read(cx).candidate),
        Node::lookup("zk1")
    );
    switch_to_guest(&mut window);
    app.quit();
    Ok(())
}

fn assert_host_actions(window: &mut VisualTestContext) {
    let body = window.debug_bounds("page-body").unwrap();
    window.update(|w, cx| {
        let controls = accessibility_snapshots(w);
        let actions: Vec<_> = controls
            .iter()
            .filter(|item| {
                item.role() == Some(ControlRole::Button) && body.contains(&item.bounds().center())
            })
            .map(|item| item.label())
            .collect();
        assert_eq!(actions.len(), 2, "{actions:?}");
        assert!(actions.contains(&Some(tr(cx, "rooms.copy"))));
        assert!(actions.contains(&Some(tr(cx, "rooms.end"))));
    });
    assert!(window.debug_bounds("room-copy-code").is_none());
}

#[test]
fn hosts_have_one_copy_action_with_the_selected_node_in_the_room_code() -> gpui::Result<()> {
    let active = rooms::Active::Terracotta {
        code: "U/YNZE-U61D-2206-HXRG".into(),
        node: Node::lookup("et2"),
    };
    with_active_room(active, |window| {
        assert_host_actions(window);
        assert!(window.debug_bounds("room-join-guide").is_none());
        assert_copy(window, "room-copy-address", "et2#U/YNZE-U61D-2206-HXRG");
    })
}

#[test]
fn hosts_without_a_node_copy_the_room_code_directly() -> gpui::Result<()> {
    let active = rooms::Active::Terracotta {
        code: "U/YNZE-U61D-2206-HXRG".into(),
        node: None,
    };
    with_active_room(active, |window| {
        assert_copy(window, "room-copy-address", "U/YNZE-U61D-2206-HXRG");
    })
}
