// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::rooms::{SakuraNode, Selection, World};
use axlauncher_ui::{QuietSwitch, settings_disclosure};

const HOST_SUPPORTED: bool = cfg!(all(windows, target_arch = "x86_64"));

impl RootView {
    pub(super) fn host_form(
        &self,
        view: &Snapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let settings = match self.rooms.provider {
            Provider::Terracotta => self.terracotta_host(view, window, cx),
            Provider::Sakura => self.sakura_host(view, window, cx),
        };
        v_flex()
            .gap_3()
            .child(self.world_group(cx))
            .child(settings)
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
        view: &Snapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let advanced = self.rooms.advanced;
        let choice = chosen.unwrap_or_else(|| tr(cx, "rooms.auto"));
        let label = format!("{} · {choice}", tr(cx, "rooms.node-selection"));
        let toggle = button("room-advanced", Tone::Plain, cx)
            .debug_selector(|| "room-advanced".into())
            .min_w_0()
            .max_w_full()
            .label(label)
            .toggled(advanced)
            .on_click(cx.listener(|v, _, window, cx| v.toggle_nodes(window, cx)));
        let key = match self.rooms.provider {
            Provider::Terracotta => "terracotta-nodes",
            Provider::Sakura => "sakura-nodes",
        };
        settings_disclosure(
            key,
            advanced,
            |arrow| {
                h_flex()
                    .w_full()
                    .min_w_0()
                    .justify_between()
                    .gap_2()
                    .child(toggle.icon(arrow))
                    .child(create.flex_shrink_0())
            },
            |cx| self.room_candidates(view, cx),
            window,
            cx,
        )
        .into_any_element()
    }

    fn toggle_nodes(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.rooms.advanced = !self.rooms.advanced;
        if self.rooms.advanced {
            self.rooms
                .node_search
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.rooms
                .node_scroll
                .set_offset(axlauncher_ui::Point::default());
            self.load_missing_nodes(cx);
        } else if self.rooms.node_request {
            rooms::stop(&self.events);
        }
        cx.notify();
    }

    fn terracotta_host(
        &self,
        view: &Snapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let create = Self::room_action("rooms.create", true, cx)
            .debug_selector(|| "room-create-terracotta".into())
            .disabled(self.host_world(view).is_none())
            .on_click(cx.listener(|v, _, _, cx| v.publish_terracotta(cx)));
        library::settings_group(tr(cx, "rooms.settings"), DesignIcon::Network, cx)
            .debug_selector(|| "room-terracotta-panel".into())
            .child(self.peer_notice(cx))
            .child(self.room_file(Provider::Terracotta, cx))
            .child(self.host_controls(
                create,
                self.rooms.candidate.map(|node| node.id),
                view,
                window,
                cx,
            ))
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

    fn sakura_host(
        &self,
        view: &Snapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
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
        .when(!HOST_SUPPORTED || !login, |group| {
            group.child(self.room_file(Provider::Sakura, cx))
        })
        .when(HOST_SUPPORTED && !login, |group| {
            group
                .child(self.room_protection(selected, cx))
                .child(Self::room_note("rooms.exposure", cx))
                .child(self.host_controls(create, selected.map(Selection::name), view, window, cx))
        })
        .into_any_element()
    }

    fn room_protection(&self, selected: Option<&Selection>, cx: &Context<'_, Self>) -> AnyElement {
        let required = selected.is_some_and(Selection::requires_password);
        let protected = required || self.rooms.protected;
        let switch = QuietSwitch::new("room-protection", tr(cx, "rooms.protect"), protected)
            .disabled(required || self.rooms.node_request)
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
