// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Form {
    pub(super) fn join_invite(&mut self) -> Option<Invite> {
        let invite = self.invite.as_ref()?;
        self.manual = invite.can_retry_sakura();
        if self.manual {
            Some(invite.clone())
        } else {
            self.invite.take()
        }
    }

    pub(super) fn observe_room(&mut self, view: &Snapshot) {
        self.problem = view.failure;
        if self.manual
            && !matches!(view.phase, Phase::Preparing | Phase::Opening)
            && view.failure != Some(Failure::Manual)
        {
            self.clear_invite();
        }
    }
}

impl RootView {
    pub(super) fn observe_room(&mut self, view: &Snapshot, cx: &mut App) {
        self.rooms.observe_room(view);
        if !matches!(view.phase, Phase::Active | Phase::Degraded)
            || self.rooms.code.read(cx).value().is_empty()
        {
            return;
        }
        if let Err(error) = cx.update_window(self.rooms.window, |_, window, cx| {
            self.rooms
                .code
                .update(cx, |s, cx| s.set_value("", window, cx));
        }) {
            tracing::debug!(%error, "Room joined after its window closed");
        }
    }

    pub(super) fn guest_form(
        &self,
        view: &Snapshot,
        wide: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let terra = self.rooms.provider == Provider::Terracotta;
        let entered = self.rooms.code.read(cx).value();
        let parsed = Invite::parse(&entered, "").ok();
        let invite = self.rooms.invite.as_ref().or(parsed.as_ref());
        let mismatch = invite.is_some_and(|invite| !self.rooms.provider.accepts(invite));
        let retry = self.rooms.manual && view.failure == Some(Failure::Manual);
        let ready = self.rooms.invite.is_some() || !entered.trim().is_empty();
        let supported = !terra || cfg!(all(windows, target_arch = "x86_64"));
        let join = Self::room_action(
            if retry {
                "rooms.test-again"
            } else {
                "rooms.join"
            },
            true,
            cx,
        )
        .debug_selector(|| "room-confirm-join".into())
        .disabled(!ready || mismatch || !supported)
        .on_click(cx.listener(|v, _, w, cx| v.confirm_join(w, cx)));
        let content = if let Some(invite) = &self.rooms.invite {
            self.retry_invite(invite, join, retry, cx)
        } else {
            self.invite_fields(join, wide, cx)
        };
        library::settings_group(tr(cx, "rooms.invite"), DesignIcon::Link, cx)
            .debug_selector(|| "room-invite-panel".into())
            .child(content)
            .when(mismatch, |group| {
                group.child(Self::room_note("rooms.wrong-provider", cx))
            })
            .when(!mismatch, |group| {
                group.children(invite.map(|i| Self::invite_details(i, cx)))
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
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) && self.rooms.invite.is_none() {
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
            && self.rooms.invite.is_none()
            && matches!(
                rooms::snapshot(&self.events).phase,
                Phase::Idle | Phase::Failed
            )
        {
            self.confirm_join(window, cx);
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

    fn retry_invite(
        &self,
        invite: &Invite,
        join: Button,
        manual: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let change = Self::room_action("rooms.edit", false, cx)
            .debug_selector(|| "room-edit".into())
            .on_click(cx.listener(|v, _, _, cx| {
                v.rooms.problem = None;
                v.rooms.clear_invite();
                cx.notify();
            }));
        h_flex()
            .flex_wrap()
            .gap_2()
            .justify_end()
            .when(manual, |row| {
                let url = format!("https://{}/", invite.destination());
                row.child(
                    Self::room_action("rooms.browser", false, cx)
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
            })
            .child(change)
            .child(join)
            .into_any_element()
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

    pub(super) fn prepare_join(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Invite> {
        if self.rooms.invite.is_some() {
            return self.rooms.join_invite();
        }
        let invite = match Invite::parse(&self.rooms.code.read(cx).value(), "") {
            Ok(invite) if self.rooms.provider.accepts(&invite) => invite,
            Ok(_) => return None,
            Err(error) => {
                self.rooms.problem = Some(error);
                cx.notify();
                return None;
            }
        };
        if matches!(invite, Invite::Terracotta { .. }) {
            return Some(invite);
        }
        self.rooms.invite = Some(invite);
        self.rooms
            .code
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.rooms.join_invite()
    }

    fn confirm_join(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.rooms.provider == Provider::Terracotta
            && !cfg!(all(windows, target_arch = "x86_64"))
        {
            return;
        }
        let Some(invite) = self.prepare_join(window, cx) else {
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
