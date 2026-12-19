// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Launcher pins never rewrite the game's server list.
use super::{RootView, info};
use crate::i18n::tr;
use axlauncher_core::desktop::{
    launching::quick::{Destination, server_status},
    settings::Server,
};
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Disableable, Div, Entity, Input, InputState,
    IntoElement, Window, WindowExt, div, h_flex, library, open_quiet_dialog, prelude::*,
    primary_button, px, v_flex,
};

impl RootView {
    pub(super) fn home_servers(&self) -> Vec<&Server> {
        let mut items = Vec::new();
        let Some(instance) = self.instances.selected() else {
            return items;
        };
        if let Some(pins) = self
            .settings
            .as_ref()
            .and_then(|s| s.home().servers.get(&instance.preference_key()))
        {
            items.extend(pins);
        }
        items.extend(&self.home.quick.inventory.servers);
        let mut seen = std::collections::HashSet::new();
        items.retain(|s| seen.insert(s.address.to_ascii_lowercase()));
        items
    }
    pub(super) fn server_detail(&self, server: &Server, cx: &App) -> String {
        let address = &server.address;
        let label = match self.home.quick.statuses.get(address) {
            None => String::new(),
            Some(None) => tr(cx, "server.offline").into(),
            Some(Some((online, max))) => format!("{online}/{max} {}", tr(cx, "server.online")),
        };
        let local = matches!(address.split(':').next(), Some("localhost" | "127.0.0.1"))
            || address.starts_with("[::1]");
        let mut parts = vec![address.as_str()];
        if local {
            parts.push(tr(cx, "server.local"));
        }
        if !label.is_empty() {
            parts.push(&label);
        }
        parts.join(tr(cx, "modpack-install.detail-separator"))
    }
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
        let mut result = info::card(cx).child(heading);
        if items.is_empty() {
            result = result.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .text_sm()
                    .child(tr(cx, "server.empty")),
            );
        }
        for item in items.into_iter().take(4) {
            result = result.child(self.server_row(item, cx));
        }
        let add = library::button("server-add", library::Tone::Subtle, cx)
            .icon(DesignIcon::Plus)
            .label(tr(cx, "server.add"))
            .disabled(
                self.instances.selected().is_none()
                    || self.settings_readonly()
                    || self.home.widgets.saving,
            )
            .on_click(cx.listener(|view, _, window, cx| view.add_server(window, cx)));
        result.child(add)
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
        let join = Destination::server(&server.address).map(|t| self.quick_button(t, false, cx));
        let address = server.address.clone();
        let key = self
            .instances
            .selected()
            .map(|entry| entry.preference_key())
            .unwrap_or_default();
        let pinned = self
            .settings
            .as_ref()
            .and_then(|s| s.home().servers.get(&key))
            .is_some_and(|v| v.contains(server));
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
        self.save_home(prefs, window, cx);
    }
    fn add_server(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(instance) = self.instances.selected() else {
            return;
        };
        let key = instance.preference_key();
        let name = cx.new(|cx| InputState::new(window, cx));
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("localhost:25565"));
        let view = cx.entity();
        let name_watch = cx.observe(&name, |_, _, cx| cx.notify());
        let address_watch = cx.observe(&address, |_, _, cx| cx.notify());
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            let _subscriptions = (&name_watch, &address_watch);
            let action = save_button(&view, key.clone(), name.clone(), address.clone(), cx);
            dialog
                .title(tr(cx, "server.add"))
                .child(tr(cx, "server.name"))
                .child(Input::new(&name).w_full())
                .child(tr(cx, "server.address"))
                .child(Input::new(&address).w_full())
                .child(action)
        });
    }
}

fn save_button(
    view: &Entity<RootView>,
    key: String,
    name: Entity<InputState>,
    address: Entity<InputState>,
    cx: &App,
) -> axlauncher_ui::Button {
    let invalid = Destination::server(&address.read(cx).value()).is_none()
        || name.read(cx).value().trim().is_empty()
        || name.read(cx).value().trim().len() > 128;
    let root = view.clone();
    primary_button("pin-server", invalid, cx)
        .h(px(40.))
        .label(tr(cx, "server.add"))
        .on_click(move |_, window, cx| {
            let address = address.read(cx).value().trim().to_owned();
            let name = name.read(cx).value().trim().to_owned();
            if Destination::server(&address).is_none() || name.is_empty() || name.len() > 128 {
                return;
            }
            root.update(cx, |view, cx| {
                let mut prefs = view.home_preferences();
                let entries = prefs.servers.entry(key.clone()).or_default();
                entries.retain(|s| !s.address.eq_ignore_ascii_case(&address));
                entries.insert(
                    0,
                    Server {
                        name: name.clone(),
                        address: address.clone(),
                    },
                );
                view.save_home(prefs, window, cx);
                window.close_dialog(cx);
            });
        })
}
