// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::rooms::{Selection, World};
use axlauncher_ui::{QuietMenuItem, QuietSwitch, px, quiet_dropdown};

const HOST_SUPPORTED: bool = cfg!(all(windows, target_arch = "x86_64"));

impl RootView {
    pub(super) fn host_form(
        &self,
        view: &Snapshot,
        wide: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let world = self.detected_world();
        Self::room_columns(
            self.world_group(cx),
            self.sakura_host(view, world, cx),
            wide,
        )
    }
    fn sign_in_for_room(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let panel = self.accounts.read(cx).connections();
        let login = panel.update(cx, |panel, cx| panel.login_for_room(window, cx));
        cx.spawn(async move |root, cx| {
            let id = login.await.ok()?;
            root.update(cx, |v, cx| v.room_signed_in(id, cx)).ok()
        })
        .detach();
    }

    fn room_signed_in(&mut self, id: ConnectionId, cx: &mut Context<'_, Self>) {
        if self.page == Page::Rooms && self.sakura_id(cx) == Some(id) {
            self.load_missing_nodes(cx);
        }
    }

    fn room_account(&mut self, login: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        if login {
            self.sign_in_for_room(window, cx);
        } else {
            self.rooms.returning = true;
            self.room_login(window, cx);
        }
    }

    fn sakura_id(&self, cx: &App) -> Option<ConnectionId> {
        self.accounts.read(cx).connections().read(cx).sakura_id()
    }

    pub(super) fn load_missing_nodes(&mut self, cx: &mut Context<'_, Self>) {
        if !HOST_SUPPORTED || self.rooms.role != Role::Host {
            return;
        }
        let view = rooms::snapshot(&self.events);
        if !view.cleanup
            && matches!(view.phase, Phase::Idle | Phase::Failed)
            && let Some(id) = self.sakura_id(cx)
            && !view.nodes.iter().any(|s| s.connection() == id)
        {
            self.load_nodes(cx);
        }
    }

    fn load_nodes(&mut self, cx: &mut Context<'_, Self>) {
        self.rooms.protected = true;
        self.room_request(Request::Nodes, cx);
        self.rooms.loading_nodes = self.rooms.problem.is_none();
    }

    pub(super) fn select_available_node(&mut self, view: &Snapshot, cx: &App) {
        let Some(id) = self.sakura_id(cx) else { return };
        if self.selected_sakura(view, cx).is_none()
            && let Some(first) = view.nodes.iter().find(|s| s.connection() == id)
        {
            self.rooms.selected = Some((id, first.node.id));
        }
    }

    fn selected_sakura<'a>(&self, view: &'a Snapshot, cx: &App) -> Option<&'a Selection> {
        let (owner, selected) = self.rooms.selected?;
        if self.sakura_id(cx) != Some(owner) {
            return None;
        }
        view.nodes
            .iter()
            .find(|s| s.connection() == owner && s.node.id == selected)
    }

    fn sakura_host(
        &self,
        view: &Snapshot,
        world: Option<&World>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let panel = self.accounts.read(cx).connections();
        let account = panel.read(cx);
        let login = account.sakura_id().is_none() || self.rooms.problem == Some(Failure::Login);
        let action = account
            .room_button(login, cx)
            .on_click(cx.listener(move |v, _, w, cx| v.room_account(login, w, cx)));
        let selected = self.selected_sakura(view, cx);
        let create = Self::room_action("rooms.create", true, cx)
            .disabled(
                world.is_none() || selected.is_none() || view.cleanup || self.rooms.loading_nodes,
            )
            .on_click(cx.listener(|v, _, _, cx| v.publish_room(cx)));
        library::settings_group_with_actions(
            tr(cx, "connections.sakura"),
            DesignIcon::Network,
            HOST_SUPPORTED.then_some(action),
            cx,
        )
        .debug_selector(|| "room-sakura-panel".into())
        .when(HOST_SUPPORTED, |group| {
            group.child(div().text_sm().child(account.room_status(cx)))
        })
        .when(
            HOST_SUPPORTED && (!login || self.rooms.loading_nodes),
            |group| group.child(self.sakura_nodes(selected, view.cleanup, cx)),
        )
        .when(!HOST_SUPPORTED || !login, |group| {
            group.child(self.room_file(Provider::Sakura, cx))
        })
        .when(HOST_SUPPORTED && !login, |group| {
            group
                .child(self.room_protection(selected, cx))
                .child(Self::room_note("rooms.exposure", cx))
        })
        .when(HOST_SUPPORTED && !login, |group| {
            group.child(h_flex().justify_end().child(create))
        })
        .into_any_element()
    }

    fn sakura_nodes(
        &self,
        selected: Option<&Selection>,
        cleanup: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        if self.rooms.loading_nodes {
            return self.room_progress(Phase::Preparing, cx);
        }
        let key = if selected.is_some() {
            "rooms.refresh"
        } else {
            "rooms.nodes"
        };
        let nodes = Self::room_action(key, false, cx)
            .icon(DesignIcon::RefreshCw)
            .disabled(cleanup)
            .on_click(cx.listener(|v, _, _, cx| v.load_nodes(cx)));
        h_flex()
            .flex_wrap()
            .gap_2()
            .when_some(selected, |row, s| row.child(self.sakura_picker(s, cx)))
            .child(nodes)
            .into_any_element()
    }

    fn room_protection(&self, selected: Option<&Selection>, cx: &Context<'_, Self>) -> AnyElement {
        let required = selected.is_some_and(|s| s.node.required());
        let protected = required || self.rooms.protected;
        let switch = QuietSwitch::new("room-protection", tr(cx, "rooms.protect"), protected)
            .disabled(required || self.rooms.loading_nodes)
            .on_change(cx.listener(|v, on, _, cx| {
                v.rooms.protected = *on;
                cx.notify();
            }));
        let help = if required {
            "rooms.required"
        } else if protected {
            "rooms.ip"
        } else {
            "rooms.public"
        };
        v_flex()
            .gap_1()
            .child(switch)
            .child(Self::room_note(help, cx))
            .into_any_element()
    }

    fn sakura_picker(&self, selected: &Selection, cx: &Context<'_, Self>) -> AnyElement {
        let label = selected.node.name.clone();
        let trigger = button("room-sakura-node", Tone::Normal, cx)
            .min_w_0()
            .max_w_full()
            .accessibility_label(format!("{} · {label}", tr(cx, "rooms.choose-node")))
            .label(label.clone())
            .tooltip(label)
            .dropdown_caret(true);
        let owner = cx.weak_entity();
        let events = self.events.clone();
        let selected = selected.node.id;
        quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, window, cx| {
            let menu = menu.max_h(px(320.)).scrollable(true).searchable(
                tr(cx, "rooms.search"),
                window,
                cx,
            );
            Self::sakura_menu(
                menu,
                rooms::snapshot(&events).nodes,
                selected,
                owner.clone(),
            )
        })
    }

    fn sakura_menu(
        mut menu: axlauncher_ui::QuietMenu,
        nodes: Vec<Selection>,
        selected: u32,
        owner: axlauncher_ui::WeakEntity<Self>,
    ) -> axlauncher_ui::QuietMenu {
        for selection in nodes {
            menu = menu.item(Self::sakura_item(selection, selected, owner.clone()));
        }
        menu
    }

    fn sakura_item(
        selection: Selection,
        selected: u32,
        owner: axlauncher_ui::WeakEntity<Self>,
    ) -> QuietMenuItem {
        let connection = selection.connection();
        let node = selection.node;
        let id = node.id;
        QuietMenuItem::new(node.name)
            .id(("room-sakura-node", id as usize))
            .subtitle(node.host)
            .checked(selected == id)
            .on_click(Self::tile_handler(owner, move |v, _, cx| {
                v.select_sakura_node(connection, id, cx);
            }))
    }

    fn select_sakura_node(
        &mut self,
        connection: ConnectionId,
        id: u32,
        cx: &mut Context<'_, Self>,
    ) {
        if self.sakura_id(cx) != Some(connection) {
            return;
        }
        self.rooms.selected = Some((connection, id));
        self.rooms.protected = true;
        cx.notify();
    }

    fn publish_room(&mut self, cx: &mut Context<'_, Self>) {
        let view = rooms::snapshot(&self.events);
        if !HOST_SUPPORTED || view.cleanup || self.rooms.loading_nodes {
            return;
        }
        let Some(selection) = self.selected_sakura(&view, cx).cloned() else {
            return;
        };
        let Some(world) = self.detected_world().cloned() else {
            return;
        };
        let protected = self.rooms.protected || selection.node.required();
        self.rooms.protected = true;
        self.room_request(
            Request::Host {
                world,
                source: self.rooms.frpc.clone(),
                selection,
                protected,
            },
            cx,
        );
        self.watch_world(cx);
    }
}
