// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Form {
    fn entering_address(&self, cx: &App) -> bool {
        self.code.read(cx).value().contains(':')
    }

    pub(super) fn join_invite(&mut self) -> Option<Invite> {
        let invite = self.invite.as_ref()?;
        self.manual = matches!(invite, Invite::Sakura { host, .. } if host.ends_with(".natfrp.io"));
        if self.manual || matches!(invite, Invite::Terracotta { .. }) {
            Some(invite.clone())
        } else {
            self.invite.take()
        }
    }

    pub(super) fn observe_room(&mut self, view: &Snapshot) {
        self.problem = view.failure;
        if matches!(view.phase, Phase::Active | Phase::Degraded)
            || (self.manual
                && !matches!(view.phase, Phase::Preparing | Phase::Opening)
                && view.failure != Some(Failure::Manual))
        {
            self.invite = None;
            self.manual = false;
        }
    }
}

impl RootView {
    pub(super) fn guest_form(
        &self,
        view: &Snapshot,
        wide: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let content = match self.rooms.invite.as_ref() {
            None => self.invite_fields(view.phase == Phase::Probing, cx),
            Some(invite) => self.review_invite(invite, view, cx),
        };
        let group = library::settings_group(tr(cx, "rooms.invite"), DesignIcon::Link, cx)
            .debug_selector(|| "room-invite-panel".into())
            .child(content);
        if matches!(self.rooms.invite, Some(Invite::Sakura { .. }))
            || self.rooms.invite.is_none()
                && self.rooms.entering_address(cx)
                && view.phase != Phase::Probing
        {
            return group.into_any_element();
        }
        Self::room_columns(group, self.room_candidates(view, cx), wide)
    }

    pub(super) fn invite_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change)
            && input == &self.rooms.code
            && !self.rooms.password.read(cx).value().is_empty()
        {
            self.rooms
                .password
                .update(cx, |s, cx| s.set_value("", window, cx));
        }
        if matches!(event, InputEvent::Change) {
            self.rooms.problem = self
                .rooms
                .problem
                .filter(|e| !matches!(e, Failure::Invite | Failure::Checksum));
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
            self.parse_invite(window, cx);
        }
    }

    fn invite_fields(&self, testing: bool, cx: &Context<'_, Self>) -> AnyElement {
        let address = self.rooms.entering_address(cx);
        let separate = address && !self.rooms.code.read(cx).value().contains('#');
        let review = Self::room_action("rooms.review", true, cx)
            .icon(DesignIcon::ArrowRight)
            .disabled(testing || self.rooms.code.read(cx).value().trim().is_empty())
            .on_click(cx.listener(|v, _, w, cx| v.parse_invite(w, cx)));
        v_flex()
            .gap_4()
            .child(
                text_input(&self.rooms.code, false, cx)
                    .id("rooms.code")
                    .aria_label(tr(cx, "rooms.code"))
                    .w_full(),
            )
            .when(separate, |col| {
                col.child(
                    div().debug_selector(|| "room-password".into()).child(
                        text_input(&self.rooms.password, false, cx)
                            .id("rooms.password")
                            .aria_label(tr(cx, "rooms.password"))
                            .w_full(),
                    ),
                )
            })
            .child(h_flex().justify_end().child(review))
            .into_any_element()
    }
    fn authorization(address: String, cx: &App) -> Button {
        let url = format!("https://{address}/");
        Self::room_action("rooms.browser", false, cx).on_click(move |_, _, cx| cx.open_url(&url))
    }
    pub(super) fn parse_invite(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let invite = Invite::parse(
            &self.rooms.code.read(cx).value(),
            &self.rooms.password.read(cx).value(),
        );
        self.rooms.manual = false;
        match invite {
            Ok(invite) => {
                self.rooms.invite = Some(invite);
                self.rooms.problem = None;
                self.rooms
                    .code
                    .update(cx, |s, cx| s.set_value("", window, cx));
                self.rooms
                    .password
                    .update(cx, |s, cx| s.set_value("", window, cx));
            }
            Err(error) => self.rooms.problem = Some(error),
        }
        cx.notify();
    }
    fn review_invite(
        &self,
        invite: &Invite,
        view: &Snapshot,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let (details, ready) = self.invite_details(invite, cx);
        let change =
            Self::room_action("rooms.edit", false, cx).on_click(cx.listener(|v, _, _, cx| {
                v.rooms.problem = None;
                v.rooms.invite = None;
                v.rooms.manual = false;
                cx.notify();
            }));
        let retry = self.rooms.manual && view.failure == Some(Failure::Manual);
        let key = if retry {
            "rooms.test-again"
        } else {
            "rooms.join"
        };
        let join = Self::room_action(key, true, cx)
            .debug_selector(|| "room-confirm-join".into())
            .disabled(!ready || view.phase == Phase::Probing)
            .on_click(cx.listener(|v, _, _, cx| v.confirm_join(cx)));
        details
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_end()
                    .when(retry, |row| {
                        row.child(Self::authorization(invite.destination(), cx))
                    })
                    .child(change)
                    .child(join),
            )
            .into_any_element()
    }

    fn invite_details(
        &self,
        invite: &Invite,
        cx: &Context<'_, Self>,
    ) -> (axlauncher_ui::Div, bool) {
        match invite {
            Invite::Terracotta { unknown, code, .. } => {
                let warning = unknown.then(|| Self::room_note("rooms.unknown", cx));
                let col = v_flex()
                    .gap_3()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(Self::room_note("rooms.terracotta", cx))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(code.clone())),
                    )
                    .children(warning)
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(crate::i18n::interpolate(
                                tr(cx, "rooms.peer"),
                                &[("player", &self.room_player(cx))],
                            )),
                    )
                    .child(self.room_file(Provider::Terracotta, cx));
                (col, cfg!(all(windows, target_arch = "x86_64")))
            }
            Invite::Sakura { password, .. } => {
                let col = v_flex()
                    .gap_3()
                    .child(format!("SakuraFrp · {}", invite.destination()))
                    .children(password.as_ref().map(|_| Self::room_note("rooms.auth", cx)));
                (col, true)
            }
        }
    }

    fn room_player(&self, cx: &App) -> String {
        self.accounts
            .read(cx)
            .selected()
            .map_or_else(|| "Anonymous".to_owned(), |player| player.name().to_owned())
    }

    fn confirm_join(&mut self, cx: &mut Context<'_, Self>) {
        let Some(invite) = self.rooms.join_invite() else {
            return;
        };
        self.room_request(
            Request::Join {
                invite,
                player: self.room_player(cx),
                source: self.rooms.terra.clone(),
                node: self.rooms.chosen_node(),
            },
            cx,
        );
    }
}
