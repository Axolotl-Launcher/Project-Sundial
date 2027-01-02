// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{ClipboardItem, Div, NotificationType, WindowExt, px, quiet_toast};
use rooms::Active;

impl RoomsPanel {
    pub(super) fn room_active(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let Some(active) = view.active.as_ref() else {
            return div().into_any_element();
        };
        let panel = self.room_details(active, view.phase, cx);
        if matches!(active, Active::Guest { .. }) {
            return v_flex()
                .min_w_0()
                .w_full()
                .gap_3()
                .child(panel)
                .child(self.join_guide(cx))
                .into_any_element();
        }
        panel.into_any_element()
    }

    fn room_details(&self, active: &Active, phase: Phase, cx: &Context<'_, Self>) -> Div {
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
            ("rooms.address", "rooms.copy-address")
        };
        let value = active.clipboard_text();
        let copy =
            Self::copy_room(key, value.clone(), cx).debug_selector(|| "room-copy-address".into());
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
                .child(copy),
        )
        .when(phase == Phase::Degraded, |group| {
            group.child(Self::room_note("rooms.degraded", cx))
        })
        .when_some(note, |group, key| group.child(Self::room_note(key, cx)))
    }

    fn join_guide(&self, cx: &App) -> Div {
        let finish = match self.provider {
            Provider::Terracotta => "rooms.guide-terracotta",
            Provider::Sakura => "rooms.guide-sakura",
        };
        let steps = [
            ("rooms.guide-open", "rooms.guide-open-detail"),
            ("rooms.guide-direct", "rooms.guide-direct-detail"),
            ("rooms.guide-paste", "rooms.guide-paste-detail"),
            ("rooms.guide-join", finish),
        ];
        let rows = steps.iter().enumerate().map(|(index, &(title, detail))| {
            Self::guide_step(index + 1, title, detail, index + 1 == steps.len(), cx)
        });
        library::settings_group(tr(cx, "rooms.guide"), DesignIcon::BookOpen, cx)
            .debug_selector(|| "room-join-guide".into())
            .child(v_flex().children(rows))
    }

    fn guide_step(
        number: usize,
        title: &'static str,
        detail: &'static str,
        last: bool,
        cx: &App,
    ) -> Div {
        let marker = h_flex()
            .size(px(26.))
            .flex_shrink_0()
            .rounded_full()
            .justify_center()
            .bg(cx.theme().primary.opacity(0.14))
            .text_color(cx.theme().primary)
            .font_weight(FontWeight::SEMIBOLD)
            .text_sm()
            .child(number.to_string());
        let rail = v_flex()
            .items_center()
            .flex_shrink_0()
            .child(marker)
            .when(!last, |rail| {
                rail.child(div().w_px().my_1().flex_1().bg(cx.theme().border))
            });
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .when(!last, |col| col.pb_5())
            .child(
                div()
                    .line_height(px(26.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr(cx, title)),
            )
            .child(Self::room_note(detail, cx));
        h_flex()
            .debug_selector(move || title.into())
            .items_stretch()
            .gap_3()
            .child(rail)
            .child(text)
    }

    fn copy_room(key: &'static str, value: String, cx: &Context<'_, Self>) -> Button {
        Self::room_action(key, true, cx)
            .icon(DesignIcon::Copy)
            .on_click(move |_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                window.push_notification(
                    quiet_toast(NotificationType::Success, tr(cx, "rooms.copied"), cx),
                    cx,
                );
            })
    }

    fn confirm_end(&mut self, immediate: bool, cx: &mut Context<'_, Self>) {
        if immediate {
            rooms::stop(&self.events);
        } else {
            self.ending = true;
        }
        cx.notify();
    }
    fn end_controls(&self, host: bool, cx: &Context<'_, Self>) -> AnyElement {
        let key = if host { "rooms.end" } else { "rooms.leave" };
        let confirm = host && self.ending;
        let stop = Self::room_action(key, confirm, cx)
            .on_click(cx.listener(move |v, _, _, cx| v.confirm_end(!host || confirm, cx)));
        let cancel =
            Self::room_action("rooms.cancel", false, cx).on_click(cx.listener(|v, _, _, cx| {
                v.ending = false;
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
            Failure::NoNodes => "rooms.no-nodes",
            Failure::Restrictions => "rooms.restricted",
            Failure::Cleanup => "rooms.cleanup",
            Failure::Storage => "connections.storage",
        }
    }
}
