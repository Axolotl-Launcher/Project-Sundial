// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::rooms::{Selection, World};
use axlauncher_ui::QuietSwitch;
use std::num::NonZeroU16;

impl RootView {
    fn launch_world(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(i) = self.instances.selected() {
            let directory = i.location().directory().to_owned();
            self.launch(&directory, window, cx);
        }
    }
    fn choose_provider(&mut self, provider: Provider, cx: &mut Context<'_, Self>) {
        self.rooms.provider = provider;
        self.rooms.protected = true;
        self.rooms.problem = None;
        cx.notify();
    }
    pub(super) fn host_form(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let selected = self.instances.selected();
        let world = view
            .world
            .as_ref()
            .filter(|w| selected.is_some_and(|i| w.belongs_to(i.location().directory())));
        let game = self.world_group(world, cx);
        let providers = [
            (Provider::Terracotta, "rooms.terracotta"),
            (Provider::Sakura, "connections.sakura"),
        ]
        .map(|(provider, key)| {
            Self::room_action(key, self.rooms.provider == provider, cx)
                .on_click(cx.listener(move |v, _, _, cx| v.choose_provider(provider, cx)))
        });
        let provider = match self.rooms.provider {
            Provider::Terracotta => v_flex()
                .gap_3()
                .child(Self::room_note("rooms.binding", cx))
                .child(self.room_candidates(view, cx))
                .into_any_element(),
            Provider::Sakura => self.sakura_host(view, world, cx),
        };
        v_flex()
            .gap_4()
            .child(game)
            .child(
                library::settings_group(tr(cx, "rooms.provider"), DesignIcon::Network, cx).child(
                    v_flex()
                        .gap_3()
                        .py_3()
                        .child(h_flex().flex_wrap().gap_2().children(providers))
                        .child(provider),
                ),
            )
            .into_any_element()
    }
    fn world_group(&self, world: Option<&World>, cx: &Context<'_, Self>) -> AnyElement {
        let selected = self.instances.selected();
        let launch = Self::room_action("rooms.launch", false, cx)
            .disabled(selected.is_none_or(|i| self.launch_button_disabled(i, cx)))
            .on_click(cx.listener(|v, _, window, cx| v.launch_world(window, cx)));
        let scan = Self::room_action("rooms.verify", world.is_none(), cx)
            .disabled(selected.is_none())
            .on_click(cx.listener(|v, _, _, cx| v.verify_world(cx)));
        library::settings_group(tr(cx, "rooms.world"), DesignIcon::Globe, cx)
            .child(self.room_instance(cx))
            .child(library::preference_row(
                Self::room_note("rooms.lan", cx),
                launch,
                cx,
            ))
            .child(library::preference_row(
                Self::room_field(&self.rooms.port, "rooms.port", cx),
                scan,
                cx,
            ))
            .when_some(world, |col, w| {
                col.child(div().py_2().child(format!(
                    "{} · {} · 127.0.0.1:{} {}",
                    tr(cx, "rooms.verified"),
                    w.status.version,
                    w.port(),
                    w.label
                )))
            })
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
        let login =
            Self::room_action("rooms.login", false, cx).on_click(cx.listener(|v, _, w, cx| {
                v.rooms.returning = true;
                v.room_login(w, cx);
            }));
        let nodes =
            Self::room_action("rooms.nodes", false, cx).on_click(cx.listener(|v, _, _, cx| {
                v.rooms.selected = None;
                v.rooms.protected = true;
                v.room_request(Request::Nodes, cx);
            }));
        let selected = view
            .nodes
            .iter()
            .find(|s| Some(s.node.id) == self.rooms.selected);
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
        let create = Self::room_action("rooms.create", true, cx)
            .disabled(
                world.is_none() || selected.is_none() || self.rooms.frpc.is_none() || view.cleanup,
            )
            .on_click(cx.listener(|v, _, _, cx| v.publish_room(cx)));
        v_flex()
            .gap_3()
            .child(h_flex().flex_wrap().gap_2().child(login).child(nodes))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .children(view.nodes.iter().map(|s| self.sakura_node(s, cx))),
            )
            .child(self.room_file(Provider::Sakura, cx))
            .child(switch)
            .child(Self::room_note(help, cx))
            .child(Self::room_note("rooms.exposure", cx))
            .child(h_flex().child(create))
            .into_any_element()
    }
    fn sakura_node(&self, s: &Selection, cx: &Context<'_, Self>) -> Button {
        let id = s.node.id;
        let tone = if self.rooms.selected == Some(id) {
            Tone::Strong
        } else {
            Tone::Normal
        };
        button(("room-sakura-node", id as usize), tone, cx)
            .label(format!("{} · {}", s.node.name, s.node.host))
            .on_click(cx.listener(move |v, _, _, cx| {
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
