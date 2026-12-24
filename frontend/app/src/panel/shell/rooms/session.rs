// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::ClipboardItem;
use rooms::Active;

impl RootView {
    pub(super) fn room_active(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let Some(active) = view.active.as_ref() else {
            return div().into_any_element();
        };
        let note = match active {
            Active::Guest { .. } => None,
            Active::Terracotta { .. } => Some("rooms.private"),
            Active::Sakura {
                address,
                invitation,
            } if address == invitation => Some("rooms.public"),
            Active::Sakura { .. } => Some("rooms.secret"),
        };
        let (title, key) = if note.is_some() {
            ("rooms.sharing", "rooms.copy")
        } else {
            ("rooms.direct", "rooms.copy-address")
        };
        let value = active.clipboard_text();
        let copy = Self::copy_room(key, value.clone(), true, cx)
            .debug_selector(|| "room-copy-address".into());
        let standard = match active {
            Active::Terracotta {
                code,
                node: Some(_),
            } => Some(code),
            _ => None,
        };
        library::settings_group_with_actions(
            tr(cx, title),
            DesignIcon::Network,
            Some(self.end_controls(note.is_some(), cx)),
            cx,
        )
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
                .gap_3()
                .child(
                    div()
                        .min_w_0()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .max_w_full()
                        .truncate()
                        .child(value),
                )
                .child(copy)
                .when_some(standard, |row, code| {
                    row.child(
                        Self::copy_room("rooms.copy-code", code.clone(), false, cx)
                            .debug_selector(|| "room-copy-code".into()),
                    )
                }),
        )
        .when(view.phase == Phase::Degraded, |group| {
            group.child(Self::room_note("rooms.degraded", cx))
        })
        .when_some(note, |group, key| group.child(Self::room_note(key, cx)))
        .into_any_element()
    }

    fn copy_room(
        key: &'static str,
        value: String,
        primary: bool,
        cx: &Context<'_, Self>,
    ) -> Button {
        Self::room_action(key, primary, cx)
            .icon(DesignIcon::Copy)
            .on_click(cx.listener(move |v, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                v.show_operation_success(tr(cx, "rooms.copied").to_owned());
                cx.notify();
            }))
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
            .justify_end()
            .gap_2()
            .flex_wrap()
            .when(confirm, |row| {
                row.child(Self::room_note("rooms.disconnect", cx))
                    .child(cancel)
            })
            .child(stop)
            .into_any_element()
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
