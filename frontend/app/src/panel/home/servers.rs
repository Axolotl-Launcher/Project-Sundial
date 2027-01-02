// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{RootView, info};
use crate::i18n::tr;
use axlauncher_core::desktop::{
    launching::quick::{Destination, server_status},
    settings::{HomeEdit, Server},
};
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Disableable, Div, Entity, InputState, IntoElement,
    Window, WindowExt, div, h_flex, library, open_quiet_dialog, prelude::*, primary_button, px,
    text_input, v_flex,
};

impl RootView {
    fn refresh_servers(&mut self, cx: &mut Context<'_, Self>) {
        let addresses = self
            .home_servers()
            .iter()
            .take(16)
            .map(|s| s.address.clone())
            .collect();
        let runtime = self.events.runtime();
        let job = cx.background_spawn(async move { server_status(&runtime, addresses) });
        self.home.quick.checking = Some(cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |root, cx| root.show_statuses(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Home closed"));
        }));
        cx.notify();
    }
    fn show_statuses(
        &mut self,
        status: std::collections::HashMap<String, Option<(u32, u32)>>,
        cx: &mut Context<'_, Self>,
    ) {
        self.home.quick.statuses = status;
        self.home.quick.checking = None;
        cx.notify();
    }
    pub(super) fn server_card(&self, cx: &Context<'_, Self>) -> Div {
        let items = self.home_servers();
        let refresh = library::icon_button(
            "servers-refresh",
            DesignIcon::RefreshCw,
            tr(cx, "server.refresh"),
            cx,
        )
        .loading(self.home.quick.checking.is_some())
        .disabled(items.is_empty())
        .on_click(cx.listener(|root, _, _, cx| root.refresh_servers(cx)));
        let heading = info::card_heading(
            DesignIcon::Server,
            tr(cx, "home.servers-pinned"),
            refresh.into_any_element(),
            cx,
        );
        let mut body = v_flex().flex_grow(1.).gap_3();
        if items.is_empty() {
            body = body.justify_center().items_center().child(
                div()
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .text_sm()
                    .child(tr(cx, "server.empty")),
            );
        }
        for item in items.into_iter().take(4) {
            body = body.child(self.server_row(item, cx));
        }
        let add = library::button("server-add", library::Tone::Plain, cx)
            .icon(DesignIcon::Plus)
            .label(tr(cx, "server.add"))
            .disabled(
                self.instances.selected().is_none()
                    || self.settings_readonly()
                    || self.home.widgets.saving,
            )
            .on_click(cx.listener(|view, _, window, cx| view.add_server(window, cx)));
        info::card(cx)
            .child(heading)
            .child(body)
            .child(info::action_footer(add, cx))
    }
    fn server_row(&self, server: &Server, cx: &Context<'_, Self>) -> axlauncher_ui::Stateful<Div> {
        let detail = self.server_detail(server, cx);
        let text = v_flex()
            .min_w_0()
            .flex_1()
            .child(div().truncate().child(server.name.clone()))
            .child(
                div()
                    .text_xs()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(detail),
            );
        let join = self
            .instances
            .selected()
            .zip(Destination::server(&server.address))
            .map(|(instance, target)| self.quick_button(instance, target, false, cx));
        let address = server.address.clone();
        let key = self
            .instances
            .selected()
            .map(|entry| entry.preference_key())
            .unwrap_or_default();
        let pinned = self
            .settings
            .as_ref()
            .is_some_and(|s| s.pinned_servers(&key).contains(server));
        let remove =
            library::icon_button("server-unpin", DesignIcon::X, tr(cx, "server.remove"), cx)
                .disabled(self.home.widgets.saving)
                .on_click(
                    cx.listener(move |root, _, window, cx| root.unpin(&key, &address, window, cx)),
                );
        h_flex()
            .id(axlauncher_ui::ElementId::Name(
                server.address.clone().into(),
            ))
            .gap_2()
            .child(text)
            .when(pinned, |row| row.child(remove))
            .children(join)
    }
    fn unpin(&mut self, key: &str, address: &str, window: &Window, cx: &mut Context<'_, Self>) {
        let mut prefs = self.home_preferences();
        if let Some(servers) = prefs.servers.get_mut(key) {
            servers.retain(|s| s.address != address);
        }
        self.save_home(HomeEdit::Servers(prefs.servers), window, cx);
    }
    fn add_server(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(instance) = self.instances.selected() else {
            return;
        };
        let key = instance.preference_key();
        let name = cx.new(|cx| InputState::new(window, cx));
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("localhost:25565"));
        let view = cx.entity();
        let form = ServerForm { key, name, address };
        let name_watch = cx.observe(&form.name, |_, _, cx| cx.notify());
        let address_watch = cx.observe(&form.address, |_, _, cx| cx.notify());
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            let _subscriptions = (&name_watch, &address_watch);
            let action = Self::save_button(view.clone(), form.clone(), cx);
            dialog
                .title(tr(cx, "server.add"))
                .child(tr(cx, "server.name"))
                .child(text_input(&form.name, false, cx).w_full())
                .child(tr(cx, "server.address"))
                .child(text_input(&form.address, false, cx).w_full())
                .child(action)
        });
    }

    fn save_button(root: Entity<Self>, form: ServerForm, cx: &App) -> axlauncher_ui::Button {
        primary_button("pin-server", form.server(cx).is_none(), cx)
            .h(px(40.))
            .label(tr(cx, "server.add"))
            .on_click(move |_, window, cx| Self::pin_server(&root, &form, window, cx))
    }

    fn pin_server(root: &Entity<Self>, form: &ServerForm, window: &mut Window, cx: &mut App) {
        let Some(server) = form.server(cx) else {
            return;
        };
        root.update(cx, |view, cx| {
            let mut prefs = view.home_preferences();
            let entries = prefs.servers.entry(form.key.clone()).or_default();
            entries.retain(|s| !s.address.eq_ignore_ascii_case(&server.address));
            entries.insert(0, server);
            view.save_home(HomeEdit::Servers(prefs.servers), window, cx);
            window.close_dialog(cx);
        });
    }
}

#[derive(Clone)]
struct ServerForm {
    key: String,
    name: Entity<InputState>,
    address: Entity<InputState>,
}

impl ServerForm {
    fn server(&self, cx: &App) -> Option<Server> {
        let address = self.address.read(cx).value().trim().to_owned();
        Destination::server(&address)?;
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() || name.len() > 128 {
            return None;
        }
        Some(Server { name, address })
    }
}
