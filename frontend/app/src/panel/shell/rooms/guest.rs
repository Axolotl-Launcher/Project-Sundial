// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl RootView {
    pub(super) fn observe_room(&mut self, view: &Snapshot, cx: &mut App) {
        self.rooms.problem = view.failure;
        if !matches!(view.phase, Phase::Active | Phase::Degraded)
            || self.rooms.code.read(cx).value().is_empty()
        {
            return;
        }
        if let Err(error) = cx.update_window(self.rooms.window, |_, window, cx| {
            self.rooms.clear_invite(window, cx);
        }) {
            tracing::debug!(%error, "Room joined after its window closed");
        }
    }

    pub(super) fn guest_form(&self, wide: bool, cx: &Context<'_, Self>) -> AnyElement {
        let terra = self.rooms.provider == Provider::Terracotta;
        let entered = self.rooms.code.read(cx).value();
        let invite = Invite::parse(&entered, "").ok();
        let mismatch = invite
            .as_ref()
            .is_some_and(|i| !self.rooms.provider.accepts(i));
        let ready = !entered.trim().is_empty();
        let supported = !terra || cfg!(all(windows, target_arch = "x86_64"));
        let join = Self::room_action("rooms.join", true, cx)
            .debug_selector(|| "room-confirm-join".into())
            .disabled(!ready || mismatch || !supported)
            .on_click(cx.listener(|v, _, _, cx| v.confirm_join(cx)));
        library::settings_group(tr(cx, "rooms.invite"), DesignIcon::Link, cx)
            .debug_selector(|| "room-invite-panel".into())
            .child(self.invite_fields(join, wide, cx))
            .when(mismatch, |group| {
                group.child(Self::room_note("rooms.wrong-provider", cx))
            })
            .when(!mismatch, |group| {
                group.children(invite.as_ref().map(|i| Self::invite_details(i, cx)))
            })
            .when(terra && ready, |group| {
                group
                    .when(supported, |group| group.child(self.peer_notice(cx)))
                    .child(self.room_file(Provider::Terracotta, cx))
            })
            .into_any_element()
    }

    pub(super) fn invite_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.rooms.problem = None;
            cx.notify();
            return;
        }
        if matches!(
            event,
            InputEvent::PressEnter {
                secondary: false,
                shift: false
            }
        ) && self.page == Page::Rooms
            && self.rooms.role == Role::Guest
            && matches!(
                rooms::snapshot(&self.events).phase,
                Phase::Idle | Phase::Failed
            )
        {
            self.confirm_join(cx);
        }
    }

    fn invite_fields(&self, join: Button, wide: bool, cx: &App) -> AnyElement {
        let input = text_input(&self.rooms.code, false, cx)
            .id("rooms.code")
            .aria_label(tr(cx, "rooms.code"))
            .w_full();
        if wide {
            h_flex()
                .gap_3()
                .child(div().flex_1().min_w_0().child(input))
                .child(join)
                .into_any_element()
        } else {
            v_flex()
                .gap_3()
                .child(input)
                .child(h_flex().justify_end().child(join))
                .into_any_element()
        }
    }

    fn invite_details(invite: &Invite, cx: &App) -> AnyElement {
        let note = match invite {
            Invite::Terracotta { unknown, .. } => unknown.then_some("rooms.unknown"),
            Invite::Sakura { password, .. } => password.as_ref().map(|_| "rooms.auth"),
        };
        v_flex()
            .gap_1()
            .debug_selector(|| "room-preview".into())
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(invite.destination()),
            )
            .when_some(note, |col, key| col.child(Self::room_note(key, cx)))
            .into_any_element()
    }

    pub(super) fn prepare_join(&mut self, cx: &mut Context<'_, Self>) -> Option<Invite> {
        match Invite::parse(&self.rooms.code.read(cx).value(), "") {
            Ok(invite) => self.rooms.provider.accepts(&invite).then_some(invite),
            Err(error) => {
                self.rooms.problem = Some(error);
                cx.notify();
                None
            }
        }
    }

    fn confirm_join(&mut self, cx: &mut Context<'_, Self>) {
        if self.rooms.provider == Provider::Terracotta
            && !cfg!(all(windows, target_arch = "x86_64"))
        {
            return;
        }
        let Some(invite) = self.prepare_join(cx) else {
            return;
        };
        self.room_request(
            Request::Join {
                invite,
                player: self.room_player(cx),
                source: self.rooms.terra.clone(),
            },
            cx,
        );
    }
}
