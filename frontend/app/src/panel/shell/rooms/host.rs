// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::rooms::{SakuraNode, Selection, World};
use axlauncher_ui::{QuietMenuItem, QuietSwitch, px, quiet_dropdown};

const HOST_SUPPORTED: bool = cfg!(all(windows, target_arch = "x86_64"));

impl RootView {
    pub(super) fn host_form(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let settings = match self.rooms.provider {
            Provider::Terracotta => self.terracotta_host(view, cx),
            Provider::Sakura => self.sakura_host(view, cx),
        };
        v_flex()
            .gap_3()
            .child(self.world_group(cx))
            .child(settings)
            .when(
                self.rooms.advanced && self.rooms.provider == Provider::Terracotta,
                |col| col.child(self.room_candidates(view, cx)),
            )
            .into_any_element()
    }

    fn host_world(&self, view: &Snapshot) -> Option<&World> {
        if !HOST_SUPPORTED
            || !matches!(view.phase, Phase::Idle | Phase::Failed)
            || self.rooms.provider == Provider::Sakura && view.cleanup
        {
            return None;
        }
        self.detected_world()
    }

    fn host_controls(
        &self,
        create: Button,
        chosen: Option<&str>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let advanced = self.rooms.advanced;
        let choice = chosen.unwrap_or_else(|| tr(cx, "rooms.auto"));
        let label = format!("{} · {choice}", tr(cx, "rooms.node-selection"));
        let toggle = button("room-advanced", Tone::Plain, cx)
            .debug_selector(|| "room-advanced".into())
            .max_w_full()
            .label(label)
            .icon(if advanced {
                DesignIcon::ChevronDown
            } else {
                DesignIcon::ChevronRight
            })
            .on_click(cx.listener(|v, _, _, cx| v.toggle_nodes(cx)));
        h_flex()
            .justify_between()
            .flex_wrap()
            .gap_2()
            .child(toggle)
            .child(create)
            .into_any_element()
    }

    fn toggle_nodes(&mut self, cx: &mut Context<'_, Self>) {
        self.rooms.advanced = !self.rooms.advanced;
        if self.rooms.advanced {
            self.load_missing_nodes(cx);
        } else if self.rooms.loading_nodes || rooms::snapshot(&self.events).phase == Phase::Probing
        {
            rooms::stop(&self.events);
        }
        cx.notify();
    }

    fn terracotta_host(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let create = Self::room_action("rooms.create", true, cx)
            .debug_selector(|| "room-create-terracotta".into())
            .disabled(self.host_world(view).is_none())
            .on_click(cx.listener(|v, _, _, cx| v.publish_terracotta(cx)));
        library::settings_group(tr(cx, "rooms.settings"), DesignIcon::Network, cx)
            .debug_selector(|| "room-terracotta-panel".into())
            .child(self.peer_notice(cx))
            .child(self.room_file(Provider::Terracotta, cx))
            .child(self.host_controls(create, self.rooms.candidate.map(|node| node.id), cx))
            .into_any_element()
    }

    fn publish_terracotta(&mut self, cx: &mut Context<'_, Self>) {
        let Some(world) = self.host_world(&rooms::snapshot(&self.events)).cloned() else {
            return;
        };
        self.room_request(
            Request::HostTerracotta {
                world,
                player: self.room_player(cx),
                source: self.rooms.terra.clone(),
                node: self.rooms.candidate,
            },
            cx,
        );
        self.watch_world(cx);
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
        if self.sakura_id(cx) == Some(id) {
            self.rooms.problem = None;
            self.load_missing_nodes(cx);
            cx.notify();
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
        if !HOST_SUPPORTED
            || self.page != Page::Rooms
            || !self.rooms.advanced
            || self.rooms.role != Role::Host
            || self.rooms.provider != Provider::Sakura
        {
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

    fn selected_sakura<'a>(&self, view: &'a Snapshot, cx: &App) -> Option<&'a Selection> {
        let (owner, selected) = self.rooms.selected?;
        if self.sakura_id(cx) != Some(owner) {
            return None;
        }
        view.nodes
            .iter()
            .find(|s| s.connection() == owner && s.id() == selected)
    }

    fn sakura_host(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let panel = self.accounts.read(cx).connections();
        let account = panel.read(cx);
        let login = account.sakura_id().is_none() || self.rooms.problem == Some(Failure::Login);
        let action = account
            .room_button(login, cx)
            .on_click(cx.listener(move |v, _, w, cx| v.room_account(login, w, cx)));
        let selected = self.selected_sakura(view, cx);
        let create = Self::room_action("rooms.create", true, cx)
            .debug_selector(|| "room-create-sakura".into())
            .disabled(self.host_world(view).is_none())
            .on_click(cx.listener(|v, _, _, cx| v.publish_room(cx)));
        library::settings_group_with_actions(
            tr(cx, "connections.sakura"),
            DesignIcon::Network,
            HOST_SUPPORTED.then_some(action),
            cx,
        )
        .debug_selector(|| "room-sakura-panel".into())
        .when_some(
            account.room_notice().filter(|_| HOST_SUPPORTED),
            |group, key| group.child(Self::room_note(key, cx)),
        )
        .when(HOST_SUPPORTED && !login && self.rooms.advanced, |group| {
            group.child(self.sakura_nodes(selected, view, cx))
        })
        .when(!HOST_SUPPORTED || !login, |group| {
            group.child(self.room_file(Provider::Sakura, cx))
        })
        .when(HOST_SUPPORTED && !login, |group| {
            group
                .child(self.room_protection(selected, cx))
                .child(Self::room_note("rooms.exposure", cx))
        })
        .when(HOST_SUPPORTED && !login, |group| {
            group.child(self.host_controls(create, selected.map(Selection::name), cx))
        })
        .into_any_element()
    }

    fn sakura_nodes(
        &self,
        selected: Option<&Selection>,
        view: &Snapshot,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        if self.rooms.loading_nodes {
            return self.room_progress(Phase::Preparing, cx);
        }
        let owner = self
            .sakura_id(cx)
            .filter(|id| view.nodes.iter().any(|s| s.connection() == *id));
        let key = if owner.is_some() {
            "rooms.refresh"
        } else {
            "rooms.nodes"
        };
        let nodes = Self::room_action(key, false, cx)
            .icon(DesignIcon::RefreshCw)
            .disabled(view.cleanup)
            .on_click(cx.listener(|v, _, _, cx| v.load_nodes(cx)));
        h_flex()
            .flex_wrap()
            .gap_2()
            .when_some(owner, |row, id| {
                row.child(self.sakura_picker(id, selected, cx))
            })
            .child(nodes)
            .into_any_element()
    }

    fn room_protection(&self, selected: Option<&Selection>, cx: &Context<'_, Self>) -> AnyElement {
        let required = selected.is_some_and(Selection::requires_password);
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

    fn sakura_picker(
        &self,
        id: ConnectionId,
        selected: Option<&Selection>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let label =
            selected.map_or_else(|| tr(cx, "rooms.auto").to_owned(), |s| s.name().to_owned());
        let trigger = button("room-sakura-node", Tone::Normal, cx)
            .min_w_0()
            .max_w_full()
            .accessibility_label(format!("{} · {label}", tr(cx, "rooms.choose-node")))
            .label(label.clone())
            .tooltip(label)
            .dropdown_caret(true);
        let owner = cx.weak_entity();
        let events = self.events.clone();
        let selected = selected.map(Selection::id);
        quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, window, cx| {
            let menu = menu.max_h(px(320.)).scrollable(true).searchable(
                tr(cx, "rooms.search"),
                window,
                cx,
            );
            Self::sakura_menu(
                menu,
                rooms::snapshot(&events)
                    .nodes
                    .into_iter()
                    .filter(|s| s.connection() == id),
                selected,
                tr(cx, "rooms.auto"),
                owner.clone(),
            )
        })
    }

    fn sakura_menu(
        mut menu: axlauncher_ui::QuietMenu,
        nodes: impl Iterator<Item = Selection>,
        selected: Option<u32>,
        automatic: &'static str,
        owner: axlauncher_ui::WeakEntity<Self>,
    ) -> axlauncher_ui::QuietMenu {
        let auto = QuietMenuItem::new(automatic)
            .checked(selected.is_none())
            .on_click(Self::tile_handler(owner.clone(), |v, _, cx| {
                v.rooms.selected = None;
                v.rooms.protected = true;
                cx.notify();
            }));
        menu = menu.item(auto);
        for selection in nodes {
            menu = menu.item(Self::sakura_item(selection, selected, owner.clone()));
        }
        menu
    }

    fn sakura_item(
        selection: Selection,
        selected: Option<u32>,
        owner: axlauncher_ui::WeakEntity<Self>,
    ) -> QuietMenuItem {
        let connection = selection.connection();
        let id = selection.id();
        QuietMenuItem::new(selection.name().to_owned())
            .id(("room-sakura-node", id as usize))
            .subtitle(selection.host().to_owned())
            .checked(selected == Some(id))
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
        let Some(world) = self.host_world(&view).cloned() else {
            return;
        };
        let Some(owner) = self.sakura_id(cx) else {
            return;
        };
        let selected = self.selected_sakura(&view, cx);
        let protected = self.rooms.protected || selected.is_some_and(Selection::requires_password);
        let selection = selected
            .cloned()
            .map_or(SakuraNode::Automatic(owner), SakuraNode::Explicit);
        self.rooms.protected = true;
        self.room_request(
            Request::HostSakura {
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
