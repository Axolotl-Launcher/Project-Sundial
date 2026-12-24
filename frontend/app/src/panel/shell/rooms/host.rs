// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::rooms::{Selection, World};
use axlauncher_ui::{QuietMenuItem, QuietSwitch, px, quiet_dropdown};
use std::num::NonZeroU16;

impl RootView {
    fn launch_world(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(i) = self.instances.selected() {
            let directory = i.location().directory().to_owned();
            self.launch(&directory, window, cx);
        }
    }
    pub(super) fn host_form(
        &self,
        view: &Snapshot,
        wide: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let selected = self.instances.selected();
        let world = view
            .world
            .as_ref()
            .filter(|w| selected.is_some_and(|i| w.belongs_to(i.location().directory())));
        Self::room_columns(
            self.world_group(world, cx),
            self.sakura_host(view, world, cx),
            wide,
        )
    }
    fn world_group(&self, world: Option<&World>, cx: &Context<'_, Self>) -> AnyElement {
        let selected = self.instances.selected();
        let launch = Self::room_action("rooms.launch", false, cx)
            .icon(DesignIcon::Play)
            .disabled(selected.is_none_or(|i| self.launch_button_disabled(i, cx)))
            .on_click(cx.listener(|v, _, window, cx| v.launch_world(window, cx)));
        let scan = Self::room_action("rooms.verify", world.is_none(), cx)
            .disabled(selected.is_none())
            .on_click(cx.listener(|v, _, _, cx| v.verify_world(cx)));
        library::settings_group(tr(cx, "rooms.world"), DesignIcon::Globe, cx)
            .child(self.room_instance(cx))
            .debug_selector(|| "room-world-panel".into())
            .child(Self::room_note("rooms.lan", cx))
            .child(Self::room_field(&self.rooms.port, "rooms.port-label", cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_end()
                    .child(launch)
                    .child(scan),
            )
            .when_some(world, |col, w| {
                col.child(div().py_2().child(format!(
                    "{} · {} · 127.0.0.1:{} {}",
                    tr(cx, "rooms.verified"),
                    w.status.version,
                    w.port(),
                    w.label
                )))
            })
            .child(Self::room_note("rooms.binding", cx))
            .into_any_element()
    }
    fn verify_world(&mut self, cx: &mut Context<'_, Self>) {
        let Some(selected) = self.instances.selected() else {
            return;
        };
        let directory = selected.location().directory().to_owned();
        let value = self.rooms.port.read(cx).value();
        let reported = match Self::reported_port(value.trim()) {
            Ok(port) => port,
            Err(()) => {
                self.rooms.problem = Some(Failure::Port);
                cx.notify();
                return;
            }
        };
        self.room_request(
            Request::Discover {
                directory,
                reported,
            },
            cx,
        );
    }
    fn sakura_host(
        &self,
        view: &Snapshot,
        world: Option<&World>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let login = button("rooms.login", Tone::Plain, cx)
            .label(tr(cx, "rooms.login"))
            .icon(DesignIcon::User)
            .on_click(cx.listener(|v, _, w, cx| {
                v.rooms.returning = true;
                v.room_login(w, cx);
            }));
        let nodes = Self::room_action(
            if view.nodes.is_empty() {
                "rooms.nodes"
            } else {
                "rooms.refresh"
            },
            false,
            cx,
        )
        .icon(DesignIcon::RefreshCw)
        .on_click(cx.listener(|v, _, _, cx| {
            v.rooms.protected = true;
            v.room_request(Request::Nodes, cx);
        }));
        let selected = view
            .nodes
            .iter()
            .find(|s| Some(s.node.id) == self.rooms.selected);
        let create = Self::room_action("rooms.create", true, cx)
            .disabled(
                world.is_none() || selected.is_none() || self.rooms.frpc.is_none() || view.cleanup,
            )
            .on_click(cx.listener(|v, _, _, cx| v.publish_room(cx)));
        library::settings_group_with_actions(
            tr(cx, "connections.sakura"),
            DesignIcon::Network,
            Some(login),
            cx,
        )
        .debug_selector(|| "room-sakura-panel".into())
        .child(
            h_flex()
                .flex_wrap()
                .gap_2()
                .when(!view.nodes.is_empty(), |row| {
                    row.child(self.sakura_picker(selected, cx))
                })
                .child(nodes),
        )
        .child(self.room_file(Provider::Sakura, cx))
        .child(self.room_protection(selected, cx))
        .child(Self::room_note("rooms.exposure", cx))
        .child(h_flex().justify_end().child(create))
        .into_any_element()
    }

    fn room_protection(&self, selected: Option<&Selection>, cx: &Context<'_, Self>) -> AnyElement {
        let required = selected.is_some_and(|s| s.node.required());
        let protected = required || self.rooms.protected;
        let switch = QuietSwitch::new("room-protection", tr(cx, "rooms.protect"), protected)
            .disabled(required)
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

    fn sakura_picker(&self, selected: Option<&Selection>, cx: &Context<'_, Self>) -> AnyElement {
        let label = selected.map_or_else(
            || tr(cx, "rooms.choose-node").to_owned(),
            |s| s.node.name.clone(),
        );
        let trigger = button("room-sakura-node", Tone::Normal, cx)
            .min_w_0()
            .max_w_full()
            .label(label.clone())
            .tooltip(label)
            .dropdown_caret(true);
        let owner = cx.weak_entity();
        let events = self.events.clone();
        let selected = self.rooms.selected;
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
        selected: Option<u32>,
        owner: axlauncher_ui::WeakEntity<Self>,
    ) -> axlauncher_ui::QuietMenu {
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
        let node = selection.node;
        let id = node.id;
        QuietMenuItem::new(node.name)
            .id(("room-sakura-node", id as usize))
            .subtitle(node.host)
            .checked(selected == Some(id))
            .on_click(Self::tile_handler(owner, move |v, _, cx| {
                v.rooms.selected = Some(id);
                v.rooms.protected = true;
                cx.notify();
            }))
    }

    fn publish_room(&mut self, cx: &mut Context<'_, Self>) {
        let view = rooms::snapshot(&self.events);
        let Some(i) = self.instances.selected() else {
            return;
        };
        let directory = i.location().directory().to_owned();
        let Some(world) = view.world.filter(|w| w.belongs_to(&directory)) else {
            return;
        };
        let Some(selection) = view
            .nodes
            .into_iter()
            .find(|s| Some(s.node.id) == self.rooms.selected)
        else {
            return;
        };
        let Some(source) = self.rooms.frpc.clone() else {
            return;
        };
        let protected = self.rooms.protected || selection.node.required();
        self.rooms.protected = true;
        self.room_request(
            Request::Host {
                directory,
                world,
                source,
                selection,
                protected,
            },
            cx,
        );
    }
    fn reported_port(raw: &str) -> Result<Option<NonZeroU16>, ()> {
        if raw.is_empty() {
            return Ok(None);
        }
        if !raw.bytes().all(|b| b.is_ascii_digit()) {
            return Err(());
        }
        raw.parse().map(Some).map_err(|_| ())
    }
}
