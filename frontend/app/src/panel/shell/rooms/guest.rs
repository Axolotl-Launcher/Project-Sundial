// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl RootView {
    pub(super) fn guest_form(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let content = match self.rooms.invite.as_ref() {
            None => self.invite_fields(view, cx),
            Some(invite) => self.review_invite(invite, view, cx),
        };
        library::settings_group(tr(cx, "rooms.invite"), DesignIcon::Link, cx)
            .child(self.room_instance(cx))
            .child(content)
            .into_any_element()
    }
    fn invite_fields(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let review = Self::room_action("rooms.review", true, cx)
            .on_click(cx.listener(|v, _, w, cx| v.parse_invite(w, cx)));
        v_flex()
            .gap_3()
            .py_3()
            .child(Self::room_note("rooms.formats", cx))
            .child(Self::room_field(&self.rooms.code, "rooms.code", cx))
            .child(Self::room_field(&self.rooms.password, "rooms.password", cx))
            .child(
                h_flex().gap_2().flex_wrap().child(review).when_some(
                    self.rooms
                        .manual
                        .clone()
                        .filter(|_| view.failure == Some(Failure::Manual)),
                    |row, address| row.child(self.authorization(address, cx)),
                ),
            )
            .into_any_element()
    }
    fn authorization(&self, address: String, cx: &Context<'_, Self>) -> AnyElement {
        let url = format!("https://{address}/");
        let link = Self::room_action("rooms.browser", false, cx)
            .on_click(move |_, _, cx| cx.open_url(&url));
        let retry = Self::room_action("rooms.test-again", false, cx)
            .on_click(cx.listener(move |v, _, _, cx| v.retry_address(&address, cx)));
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(link)
            .child(retry)
            .into_any_element()
    }
    fn retry_address(&mut self, address: &str, cx: &mut Context<'_, Self>) {
        match Invite::parse(address, "") {
            Ok(invite) => {
                self.rooms.invite = Some(invite);
                self.confirm_join(cx);
            }
            Err(error) => {
                self.rooms.problem = Some(error);
                cx.notify();
            }
        }
    }
    pub(super) fn parse_invite(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let invite = Invite::parse(
            &self.rooms.code.read(cx).value(),
            &self.rooms.password.read(cx).value(),
        );
        self.rooms.manual = None;
        match invite {
            Ok(invite) => {
                self.rooms.candidate = match &invite {
                    Invite::Terracotta { suggestion, .. } => *suggestion,
                    Invite::Sakura { .. } => None,
                };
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
        let (details, ready) = match invite {
            Invite::Terracotta { unknown, code, .. } => {
                let warning = unknown.then(|| Self::room_note("rooms.unknown", cx));
                let col = v_flex()
                    .gap_3()
                    .child(format!("{} · {code}", tr(cx, "rooms.terracotta")))
                    .children(warning)
                    .child(Self::room_note("rooms.peer", cx))
                    .child(self.room_candidates(view, cx))
                    .child(self.room_file(Provider::Terracotta, cx));
                (
                    col,
                    self.rooms.terra.is_some() && self.accounts.read(cx).selected().is_some(),
                )
            }
            Invite::Sakura { password, .. } => {
                let key = password
                    .as_ref()
                    .map_or("rooms.address-only", |_| "rooms.with-password");
                let col = v_flex()
                    .gap_3()
                    .child(format!("SakuraFrp · {}", invite.destination()))
                    .child(Self::room_note(key, cx))
                    .child(Self::room_note("rooms.auth", cx));
                (col, true)
            }
        };
        let change =
            Self::room_action("rooms.edit", false, cx).on_click(cx.listener(|v, _, _, cx| {
                v.rooms.invite = None;
                cx.notify();
            }));
        let join = Self::room_action("rooms.join", true, cx)
            .disabled(!ready)
            .on_click(cx.listener(|v, _, _, cx| v.confirm_join(cx)));
        details
            .py_3()
            .child(h_flex().gap_2().child(join).child(change))
            .into_any_element()
    }
    fn confirm_join(&mut self, cx: &mut Context<'_, Self>) {
        let Some(invite) = self.rooms.invite.take() else {
            return;
        };
        if let Invite::Sakura { host, .. } = &invite
            && host.ends_with(".natfrp.io")
        {
            self.rooms.manual = Some(invite.destination());
        }
        let player = self
            .accounts
            .read(cx)
            .selected()
            .map(|a| a.name().to_owned())
            .unwrap_or_default();
        self.room_request(
            Request::Join {
                invite,
                player,
                source: self.rooms.terra.clone(),
                node: self.rooms.candidate,
            },
            cx,
        );
    }
    fn candidate(&self, n: Node, view: &Snapshot, cx: &Context<'_, Self>) -> Button {
        let probe = view.probes.iter().find(|p| p.node == n);
        let latency = match probe {
            None => format!(" · {}", tr(cx, "rooms.untested")),
            Some(p) if p.checked.elapsed().as_secs() > 300 => {
                format!(" · {}", tr(cx, "rooms.stale"))
            }
            Some(p) => p.latency.map_or_else(
                || format!(" · {}", tr(cx, "rooms.offline")),
                |d| format!(" · {} ms", d.as_millis()),
            ),
        };
        let tone = if self.rooms.candidate == Some(n) {
            Tone::Strong
        } else {
            Tone::Normal
        };
        button(n.id, tone, cx)
            .label(format!("{} · {}{latency}", n.operator, n.id))
            .tooltip(Self::probe_details(n, probe, cx))
            .on_click(cx.listener(move |v, _, _, cx| {
                v.rooms.candidate = Some(n);
                cx.notify();
            }))
    }
    pub(super) fn room_candidates(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let auto = Self::room_action("rooms.auto", self.rooms.candidate.is_none(), cx).on_click(
            cx.listener(|v, _, _, cx| {
                v.rooms.candidate = None;
                cx.notify();
            }),
        );
        let refresh = Self::room_action("rooms.probe", false, cx)
            .on_click(cx.listener(|v, _, _, cx| v.room_request(Request::Probe, cx)));
        let candidates = Node::CATALOG
            .into_iter()
            .map(|n| self.candidate(n, view, cx));
        v_flex()
            .gap_2()
            .child(Self::room_note("rooms.candidates", cx))
            .when(self.rooms.candidate.is_some_and(|n| n.builtin), |col| {
                col.child(Self::room_note("rooms.builtin", cx))
            })
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(auto)
                    .children(candidates)
                    .child(refresh),
            )
            .into_any_element()
    }
    fn probe_details(n: Node, probe: Option<&rooms::Probe>, cx: &App) -> String {
        let mut text = format!("{} · {}", n.endpoint, n.source);
        let Some(p) = probe else {
            return text;
        };
        let state = if p.latency.is_some() {
            "rooms.reachable"
        } else {
            "rooms.probe-failed"
        };
        text.push_str(&format!(
            " · {} ({} s)",
            tr(cx, state),
            p.checked.elapsed().as_secs()
        ));
        if p.last_success.is_some() {
            text.push_str(&format!(" · {}", tr(cx, "rooms.recent")));
        }
        text
    }
}
