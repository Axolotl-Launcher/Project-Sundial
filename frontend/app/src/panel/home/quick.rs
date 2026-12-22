// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Quick Play reads one inventory per selection, never while drawing a row.
use super::recent::QuickTarget;
use super::{RootView, recent};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::{
    instance_model::Instance,
    launching::quick::{self, Inventory, World},
    settings::Server,
};
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, IntoElement, Point, ScrollHandle,
    ScrollableElement, Task, Window, div, h_flex, library, open_quiet_dialog, prelude::*, px,
    v_flex,
};
use std::path::PathBuf;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Recent,
    Worlds,
    Servers,
}

#[derive(Default)]
pub(super) struct Quick {
    tab: Tab,
    scroll: ScrollHandle,
    inventory: Inventory,
    task: Option<Task<()>>,
    pub(super) statuses: std::collections::HashMap<String, Option<(u32, u32)>>,
    pub(super) checking: Option<Task<()>>,
}

enum Entry<'a> {
    Instance(&'a Instance),
    World(&'a World),
    Server(&'a Server, Option<u64>),
}
impl Entry<'_> {
    fn last(&self) -> Option<u64> {
        match self {
            Self::Instance(i) => i.play_history().1,
            Self::World(w) => w.last,
            Self::Server(_, last) => *last,
        }
    }
}

impl RootView {
    pub(in crate::panel) fn refresh_home(&mut self, cx: &mut Context<'_, Self>) {
        self.home.stats = super::stats::Stats::collect(self.instances.entries());
        self.home.quick = Quick::default();
        if !self.home_page_is_open() {
            return;
        }
        self.load_instance_artwork(cx);
        let Some(instance) = self.instances.selected().cloned() else {
            return;
        };
        let path = instance.location().directory().to_owned();
        let job = cx.background_spawn(async move { quick::inventory(&instance) });
        self.home.quick.task = Some(cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |root, cx| root.accept_inventory(path, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Home closed"));
        }));
    }
    fn accept_inventory(
        &mut self,
        path: PathBuf,
        result: std::io::Result<Inventory>,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.instances.is_selected(&path) {
            return;
        }
        let quick = &mut self.home.quick;
        quick.task = None;
        match result {
            Ok(inventory) => quick.inventory = inventory,
            Err(error) => quick.inventory.issue = Some(error.to_string()),
        }
        cx.notify();
    }
    pub(super) fn quick_summary(&self, cx: &App) -> Option<Div> {
        let inventory = &self.home.quick.inventory;
        let count = inventory.mods?;
        let mut summary = interpolate(tr(cx, "home.mods"), &[("count", &count.to_string())]);
        if let Some(first) = inventory.worlds.first() {
            summary.push_str("  ·  ");
            summary.push_str(&interpolate(
                tr(cx, "home.last-world"),
                &[("name", &first.name)],
            ));
        }
        Some(div().text_sm().min_w_0().truncate().child(summary))
    }
    pub(super) fn home_servers(&self) -> Vec<&Server> {
        let mut items = Vec::new();
        let Some(instance) = self.instances.selected() else {
            return items;
        };
        if let Some(settings) = &self.settings {
            items.extend(settings.pinned_servers(&instance.preference_key()));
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
    fn server_entry<'a>(&self, server: &'a Server) -> Entry<'a> {
        let history = self.instances.selected().and_then(Instance::playtime);
        let last = history.and_then(|t| {
            t.server_visits
                .get(&server.address.to_ascii_lowercase())
                .copied()
        });
        Entry::Server(server, last)
    }
    fn entries(&self) -> Vec<Entry<'_>> {
        let tab = self.home.quick.tab;
        let mut entries = Vec::new();
        if tab != Tab::Servers {
            entries.extend(self.home.quick.inventory.worlds.iter().map(Entry::World));
        }
        if tab != Tab::Worlds {
            entries.extend(
                self.home_servers()
                    .into_iter()
                    .map(|s| self.server_entry(s)),
            );
        }
        if tab == Tab::Recent {
            entries.extend(self.instances.entries().map(Entry::Instance));
        }
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.last()));
        entries
    }
    pub(super) fn home_recent(&self, cx: &mut Context<'_, Self>) -> Div {
        let mut tabs = h_flex()
            .flex_shrink_0()
            .gap_2()
            .w_full()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().foreground.opacity(0.18));
        for (tab, label) in [
            (Tab::Recent, "home.recent.title"),
            (Tab::Worlds, "home.worlds"),
            (Tab::Servers, "home.servers"),
        ] {
            tabs = tabs.child(self.recent_tab(tab, label, cx));
        }
        let all = library::button("recent-all", library::Tone::Plain, cx)
            .text_color(cx.theme().foreground)
            .label(tr(cx, "home.recent.all"))
            .icon(DesignIcon::ChevronRight)
            .on_click(cx.listener(|_, _, window, cx| Self::open_all(window, cx)));
        let rows = self.quick_rows(recent::RECENT_LIMIT, cx);
        v_flex()
            .w_full()
            .h_full()
            .max_w(px(620.))
            .gap_1()
            .child(tabs.child(div().flex_1()).child(all))
            .child(recent_viewport(rows, self.home.quick.scroll.clone()))
    }
    fn recent_tab(
        &self,
        tab: Tab,
        key: &'static str,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Button {
        let text = match tab {
            Tab::Recent => tr(cx, key).to_owned(),
            Tab::Worlds => format!(
                "{}  {}",
                tr(cx, key),
                self.home.quick.inventory.worlds.len()
            ),
            Tab::Servers => format!("{}  {}", tr(cx, key), self.home_servers().len()),
        };
        let active = self.home.quick.tab == tab;
        library::button(key, library::Tone::Plain, cx)
            .label(text)
            .toggled(active)
            .when(active, |b| {
                b.border_b_2()
                    .border_color(cx.theme().primary)
                    .text_color(cx.theme().foreground)
            })
            .on_click(cx.listener(move |view, _, _, cx| {
                view.home.quick.tab = tab;
                view.home.quick.scroll.set_offset(Point::default());
                cx.notify();
            }))
    }
    fn quick_rows(&self, limit: usize, cx: &mut Context<'_, Self>) -> Div {
        let mut list = v_flex().gap_1().w_full();
        let entries = self.entries();
        let quick = &self.home.quick;
        if let Some(error) = &quick.inventory.issue {
            list = list.child(
                div()
                    .text_sm()
                    .truncate()
                    .text_color(cx.theme().danger)
                    .child(error.clone()),
            );
        }
        let key = if quick.task.is_some() {
            "home.loading"
        } else {
            "home.no-items"
        };
        if entries.is_empty() {
            return list.child(div().py_4().child(tr(cx, key)));
        }
        let time = recent::now();
        for item in entries.into_iter().take(limit) {
            list = list.child(self.quick_row(item, time, cx));
        }
        list
    }
    fn quick_row(&self, item: Entry<'_>, time: u64, cx: &mut Context<'_, Self>) -> AnyElement {
        let target = match item {
            Entry::Instance(i) => {
                return self.home_recent_row(i, time, cx).into_any_element();
            }
            Entry::World(w) => QuickTarget::World(w),
            Entry::Server(s, last) => QuickTarget::Server(s, last, self.server_detail(s, cx)),
        };
        target.row(time, cx, |destination, busy| {
            self.quick_button(destination, busy, cx)
        })
    }

    fn open_all(window: &mut Window, cx: &mut Context<'_, Self>) {
        let view = cx.entity();
        let label = tr(cx, "home.recent.title");
        open_quiet_dialog(window, cx, move |dialog, window, cx| {
            let rows = view.update(cx, |root, cx| root.quick_rows(usize::MAX, cx));
            dialog
                .title(label)
                .width(px(660.).min(window.viewport_size().width - px(48.)))
                .child(
                    v_flex()
                        .id("all-recent")
                        .max_h(window.viewport_size().height * 0.65)
                        .overflow_y_scrollbar()
                        .child(rows),
                )
        });
    }
}

fn recent_viewport(rows: Div, scroll: ScrollHandle) -> Div {
    let list = v_flex()
        .id("home-recent-rows")
        .size_full()
        .overflow_y_scroll()
        .restrict_scroll_to_axis()
        .track_scroll(&scroll)
        .child(
            rows.flex_none()
                .debug_selector(|| "home-recent-content".into()),
        );
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(list)
        .vertical_scrollbar(&scroll)
        .on_scroll(move |_, _, cx| {
            // Keep the same gesture off the cover snap even at the list's edges.
            if scroll.max_offset().y > px(0.) {
                cx.stop_propagation();
            }
        })
}
