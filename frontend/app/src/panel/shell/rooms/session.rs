// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::{launching::quick, rooms::Active};
use axlauncher_ui::ClipboardItem;

impl RootView {
    pub(super) fn room_active(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let Some(active) = view.active.as_ref() else {
            return div().into_any_element();
        };
        let hosting = active.invitation.is_some();
        let ok = view.phase == Phase::Active;
        let title = if active.terracotta {
            "rooms.terracotta"
        } else {
            "connections.sakura"
        };
        let status = if !ok {
            "rooms.degraded"
        } else if hosting {
            "rooms.sharing"
        } else {
            "rooms.ready"
        };
        let players = active.status.players.map_or_else(
            || tr(cx, "rooms.unknown-count").to_owned(),
            |(now, max)| format!("{} {now}/{max}", tr(cx, "rooms.players")),
        );
        let game = if ok {
            format!(
                "{} · {} · {} {} · {players}",
                tr(cx, status),
                active.status.version,
                tr(cx, "rooms.protocol"),
                active.status.protocol
            )
        } else {
            tr(cx, status).to_owned()
        };
        let destination = library::preference_row(
            div().child(active.address.clone()),
            Self::copy_room_value("rooms.copy-address", active.address.clone(), cx),
            cx,
        );
        let group = library::settings_group(tr(cx, title), DesignIcon::Network, cx)
            .child(div().py_2().child(game))
            .child(destination);
        let group = if let Some(invitation) = &active.invitation {
            let label = invitation
                .split_once('#')
                .map_or("rooms.public", |_| "rooms.secret");
            group.child(library::preference_row(
                Self::room_note(label, cx),
                Self::copy_room_value("rooms.copy", invitation.clone(), cx),
                cx,
            ))
        } else {
            group
                .child(self.room_instance(cx))
                .child(self.room_play(active, ok, cx))
        };
        group
            .child(self.end_controls(hosting, cx))
            .into_any_element()
    }
    fn room_play(&self, active: &Active, ok: bool, cx: &Context<'_, Self>) -> AnyElement {
        let supported = self.instances.selected().is_some_and(|i| {
            quick::supported(i) && !quick::needs_install(i) && !self.launch_button_disabled(i, cx)
        });
        let launch = Self::room_action("rooms.play", true, cx)
            .disabled(!ok || !supported)
            .on_click(cx.listener(|v, _, w, cx| v.play_room(w, cx)));
        let mut body = v_flex()
            .gap_2()
            .child(library::preference_row(
                Self::room_note("rooms.direct", cx),
                launch,
                cx,
            ))
            .child(Self::room_note("rooms.mismatch", cx))
            .child(Self::room_note("rooms.game-log", cx));
        if !active.terracotta {
            body = body.child(Self::room_note("rooms.expires", cx));
        }
        body.into_any_element()
    }
    fn play_room(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let view = rooms::snapshot(&self.events);
        let Some(active) = view.active.filter(|_| view.phase == Phase::Active) else {
            return;
        };
        let Some(game) = self.instances.selected().filter(|i| {
            quick::supported(i) && !quick::needs_install(i) && !self.launch_button_disabled(i, cx)
        }) else {
            return;
        };
        let Some(target) = quick::Destination::room(&active.address) else {
            return;
        };
        let directory = game.location().directory().to_owned();
        self.launch_to(&directory, Some(target), window, cx);
    }
    fn confirm_end(&mut self, immediate: bool, cx: &mut Context<'_, Self>) {
        if immediate {
            rooms::stop(&self.events);
        } else {
            self.rooms.ending = true;
        }
        cx.notify();
    }
    fn end_controls(&self, host: bool, cx: &Context<'_, Self>) -> AnyElement {
        let key = if host { "rooms.end" } else { "rooms.leave" };
        let confirm = host && self.rooms.ending;
        let stop = Self::room_action(key, confirm, cx)
            .on_click(cx.listener(move |v, _, _, cx| v.confirm_end(!host || confirm, cx)));
        let cancel =
            Self::room_action("rooms.cancel", false, cx).on_click(cx.listener(|v, _, _, cx| {
                v.rooms.ending = false;
                cx.notify();
            }));
        h_flex()
            .py_3()
            .gap_2()
            .flex_wrap()
            .when(confirm, |row| {
                row.child(Self::room_note("rooms.disconnect", cx))
                    .child(cancel)
            })
            .child(stop)
            .into_any_element()
    }
    fn copy_room_value(key: &'static str, text: String, cx: &App) -> Button {
        Self::room_action(key, key == "rooms.copy", cx).on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
        })
    }
    pub(super) fn room_error(error: Failure) -> &'static str {
        match error {
            Failure::Busy => "rooms.busy",
            Failure::Invite | Failure::Checksum => "rooms.invalid",
            Failure::UnknownNode => "rooms.unknown",
            Failure::Node => "rooms.node-failed",
            Failure::Untrusted => "rooms.untrusted",
            Failure::Manual => "rooms.manual",
            Failure::Password => "rooms.denied",
            Failure::Unreachable => "rooms.unreachable",
            Failure::Helper | Failure::Version | Failure::Client => "rooms.helper",
            Failure::Download => "rooms.download-failed",
            Failure::Platform => "rooms.platform",
            Failure::Port => "rooms.bad-port",
            Failure::Interrupted | Failure::Timeout => "rooms.timeout",
            Failure::Ownership => "rooms.changed",
            Failure::Conflict => "rooms.conflict",
            Failure::NoWorld => "rooms.none",
            Failure::Binding => "rooms.binding",
            Failure::HostOffline | Failure::Closed => "rooms.closed",
            Failure::Lost => "rooms.lost",
            Failure::GuestProxy => "rooms.proxy",
            Failure::HostProxy => "rooms.host-proxy",
            Failure::Protocol => "rooms.no-status",
            Failure::Login => "rooms.need-login",
            Failure::Quota => "rooms.quota",
            Failure::Restrictions => "rooms.restricted",
            Failure::Cleanup => "rooms.cleanup",
            Failure::Storage => "connections.storage",
        }
    }
}
