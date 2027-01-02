// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const SHIMU_ORIGIN: &str = "https://www.mcimg.com/";

impl Connections {
    pub(in crate::panel) fn room_button(&self, login: bool, cx: &App) -> axlauncher_ui::Button {
        let key = match self
            .pending
            .as_ref()
            .filter(|_| self.active == Provider::SakuraFrp)
        {
            Some(request) => request.progress,
            None if login => "rooms.login-nodes",
            None => "rooms.signed-in",
        };
        button("room-sakura-account", Tone::Plain, cx)
            .debug_selector(|| "room-sakura-account".into())
            .label(tr(cx, key))
            .when(login, |button| button.text_color(cx.theme().primary))
            .when(!login, |button| {
                button
                    .text_color(cx.theme().success)
                    .tooltip(tr(cx, "rooms.login"))
                    .accessibility_label(format!("{} · {}", tr(cx, key), tr(cx, "rooms.login")))
            })
            .track_focus(&self.trigger)
            .disabled(self.pending.is_some() || self.service.is_none())
    }

    pub(in crate::panel) fn room_notice(&self) -> Option<&'static str> {
        let account = &self.rows[0];
        self.message
            .filter(|_| self.active == Provider::SakuraFrp)
            .or_else(|| match account.status {
                Status::Disconnected | Status::Connected => None,
                _ => Some(Self::status(account)),
            })
    }

    pub(super) fn clear_active_row(&mut self) {
        let index = match self.active {
            Provider::SakuraFrp => 0,
            Provider::Shimu => 1,
        };
        self.rows[index] = Connection::empty(self.active);
    }

    fn status(connection: &Connection) -> &'static str {
        match connection.status {
            Status::Disconnected => "connections.off",
            Status::Connected => "connections.on",
            Status::Restricted => "connections.restricted",
            Status::Expired => "connections.expired",
            Status::CredentialUnavailable => "connections.credential",
        }
    }

    fn actions(&self, id: ConnectionId, cx: &Context<'_, Self>) -> AnyElement {
        let view = cx.weak_entity();
        let trigger = button(
            if id.provider() == Provider::Shimu {
                "shimu-actions"
            } else {
                "sakura-actions"
            },
            Tone::Normal,
            cx,
        )
        .label(tr(cx, "connections.manage"))
        .icon(DesignIcon::ChevronDown)
        .track_focus(self.focus_for(id.provider()));
        quiet_dropdown(
            trigger,
            Anchor::TopRight,
            self.pending.is_some(),
            move |menu, _, cx| Self::menu(menu, &view, id, cx),
        )
    }

    pub(in crate::panel) fn sakura_id(&self) -> Option<ConnectionId> {
        let sakura = &self.rows[0];
        sakura.id.filter(|_| sakura.status == Status::Connected)
    }

    pub(in crate::panel) fn login_for_room(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> oneshot::Receiver<ConnectionId> {
        let (send, done) = oneshot::channel();
        if self.pending.is_some() || self.step.is_some() {
            return done;
        }
        self.request(Command::Begin(Provider::SakuraFrp), window, cx);
        if self.pending.is_some() {
            self.room_login = Some(send);
        }
        done
    }

    pub(super) fn choose(
        &mut self,
        key: &'static str,
        id: ConnectionId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.active = id.provider();
        match key {
            "connections.check" => self.request(Command::Check(id), window, cx),
            "connections.reconnect" => self.request(Command::Begin(id.provider()), window, cx),
            "connections.website" => cx.open_url(match id.provider() {
                Provider::SakuraFrp => PANEL,
                Provider::Shimu => SHIMU_ORIGIN,
            }),
            _ => self.dialog(Step::Disconnect(id), cx),
        }
    }
    fn sign_in(
        &self,
        name: &'static str,
        provider: Provider,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        button(name, Tone::Normal, cx)
            .label(tr(cx, "connections.login"))
            .track_focus(self.focus_for(provider))
            .disabled(self.pending.is_some() || self.service.is_none())
            .on_click(cx.listener(move |view, _, window, cx| {
                view.request(Command::Begin(provider), window, cx)
            }))
            .into_any_element()
    }
    fn row(&self, connection: &Connection, cx: &Context<'_, Self>) -> AnyElement {
        let sakura = connection.provider == Provider::SakuraFrp;
        let (name, purpose, icon) = if sakura {
            ("connections.sakura", "connections.host", DesignIcon::Globe)
        } else {
            (
                "connections.shimu",
                "connections.shimu-purpose",
                DesignIcon::Boxes,
            )
        };
        let status = Self::status(connection);
        let active = self.active == connection.provider;
        let progress = self.pending.as_ref().filter(|_| active).map(|p| p.progress);
        let label = v_flex()
            .min_w_0()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(icon).size(px(16.)))
                    .child(div().flex_1().min_w_0().child(tr(cx, name))),
            )
            .child(
                div().text_color(cx.theme().muted_foreground).child(
                    connection
                        .name
                        .clone()
                        .unwrap_or_else(|| tr(cx, purpose).into()),
                ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, progress.unwrap_or(status))),
            )
            .when(
                sakura
                    && self
                        .service
                        .as_ref()
                        .is_some_and(|s| s.room_cleanup_pending()),
                |label| label.child(tr(cx, "rooms.cleanup")),
            )
            .when(connection.temporary, |label| {
                label.child(tr(cx, "connections.lifetime"))
            })
            .when_some(
                self.message.filter(|_| active && self.step.is_none()),
                |label, key| label.child(div().text_color(cx.theme().danger).child(tr(cx, key))),
            );
        let control = if let Some(id) = connection.id {
            self.actions(id, cx)
        } else {
            self.sign_in(name, connection.provider, cx)
        };
        library::preference_row(label, div().flex_shrink_0().child(control), cx)
            .debug_selector(move || name.into())
            .into_any_element()
    }
}

impl Render for Connections {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        library::settings_group(tr(cx, "connections.services"), DesignIcon::UserRound, cx)
            .pb_2()
            .children(self.rows.iter().map(|row| self.row(row, cx)))
    }
}

impl Connections {
    fn menu(
        mut menu: axlauncher_ui::QuietMenu,
        view: &axlauncher_ui::WeakEntity<Self>,
        id: ConnectionId,
        cx: &App,
    ) -> axlauncher_ui::QuietMenu {
        for key in [
            "connections.check",
            "connections.reconnect",
            "connections.website",
            "connections.disconnect",
        ] {
            menu = menu.item(Self::action_item(view.clone(), id, key, cx));
        }
        menu
    }

    fn action_item(
        view: axlauncher_ui::WeakEntity<Self>,
        id: ConnectionId,
        key: &'static str,
        cx: &App,
    ) -> QuietMenuItem {
        QuietMenuItem::new(tr(cx, key)).on_click(move |window, cx| {
            axlauncher_expected_discard::discard_expected(
                view.update(cx, |view, cx| view.choose(key, id, window, cx)),
                axlauncher_expected_discard::DiscardReason::EntityGone,
            );
        })
    }
}
