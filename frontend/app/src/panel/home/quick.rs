// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recent play spans all instances. The other tabs follow the current instance.
use super::recent::QuickTarget;
use super::{RootView, recent};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::{
    instance_model::Instance,
    launching::quick::{Inventory, World},
    settings::Server,
};
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, IntoElement, Point, ScrollHandle,
    ScrollableElement, Task, Window, div, h_flex, library, open_quiet_dialog, prelude::*, px,
    v_flex,
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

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
    selected: Option<PathBuf>,
    pub(super) statuses: std::collections::HashMap<String, Option<(u32, u32)>>,
    pub(super) checking: Option<Task<()>>,
}

enum Entry<'a> {
    Instance(&'a Instance),
    World(&'a Instance, &'a World),
    Server(&'a Instance, Cow<'a, Server>, Option<u64>),
}

impl Entry<'_> {
    fn last(&self) -> Option<u64> {
        match self {
            Self::Instance(i) => i.play_history().1,
            Self::World(_, w) => w.last,
            Self::Server(_, _, last) => *last,
        }
    }
}

impl RootView {
    pub(in crate::panel) fn refresh_home(&mut self, rescan: bool, cx: &mut Context<'_, Self>) {
        self.home.stats = super::stats::Stats::collect(self.instances.entries());
        if !self.home_page_is_open() {
            return;
        }
        let path = self
            .instances
            .selected()
            .map(|entry| entry.location().directory());
        let quick = &mut self.home.quick;
        let changed = path != quick.selected.as_deref();
        if changed {
            quick.selected = path.map(PathBuf::from);
            quick.statuses.clear();
            quick.checking = None;
        }
        // The Recent tab spans every instance, so a selection keeps its list position.
        if changed && quick.tab != Tab::Recent {
            quick.scroll.set_offset(Point::default());
        }
        self.refresh_inventories(rescan, cx);
    }

    fn selected_inventory(&self) -> Option<&Inventory> {
        self.home.inventories.get(self.instances.selected()?)
    }

    pub(super) fn quick_summary(&self, cx: &App) -> Option<Div> {
        let first = self.selected_inventory()?.worlds.first()?;
        let summary = interpolate(tr(cx, "home.last-world"), &[("name", &first.name)]);
        Some(
            div()
                .text_sm()
                .line_height(px(20.))
                .min_w_0()
                .truncate()
                .child(summary),
        )
    }
    pub(super) fn home_servers(&self) -> Vec<&Server> {
        self.instances
            .selected()
            .map(|entry| self.servers_for(entry))
            .unwrap_or_default()
    }

    fn servers_for(&self, instance: &Instance) -> Vec<&Server> {
        let mut items = Vec::new();
        if let Some(settings) = &self.settings {
            items.extend(settings.pinned_servers(&instance.preference_key()));
        }
        if let Some(inventory) = self.home.inventories.get(instance) {
            items.extend(&inventory.servers);
        }
        let mut seen = HashSet::new();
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
    fn entries(&self) -> Vec<Entry<'_>> {
        let mut entries = match (self.home.quick.tab, self.instances.selected()) {
            (Tab::Recent, _) => self.recent_entries(),
            (_, None) => Vec::new(),
            (Tab::Worlds, Some(selected)) => self
                .selected_inventory()
                .into_iter()
                .flat_map(|inventory| &inventory.worlds)
                .map(|world| Entry::World(selected, world))
                .collect(),
            (Tab::Servers, Some(selected)) => self
                .home_servers()
                .into_iter()
                .map(|server| saved_server(selected, server))
                .collect(),
        };
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.last()));
        entries
    }

    pub(super) fn home_recent(&self, cx: &mut Context<'_, Self>) -> Div {
        let tabs = h_flex().flex_shrink_0().gap_2().w_full().pb_2().child(
            div()
                .debug_selector(|| "home-tabs-track".into())
                .child(self.recent_tabs(cx)),
        );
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
            .child(recent_viewport(rows, self.home.quick.scroll.clone(), cx))
    }
    fn recent_tabs(&self, cx: &Context<'_, Self>) -> axlauncher_ui::QuietTabs {
        let worlds = self.selected_inventory().map_or(0, |i| i.worlds.len());
        let servers = self.home_servers().len();
        axlauncher_ui::QuietTabs::capsule("home-quick-tabs")
            .tab(None, tr(cx, "home.recent.title"))
            .tab(None, format!("{}  {worlds}", tr(cx, "home.worlds")))
            .tab(None, format!("{}  {servers}", tr(cx, "home.servers")))
            .selected_index(self.home.quick.tab as usize)
            .on_change(cx.listener(|view, index, _, cx| {
                view.home.quick.tab = [Tab::Recent, Tab::Worlds, Tab::Servers][*index];
                view.home.quick.scroll.set_offset(Point::default());
                cx.notify();
            }))
    }
    fn quick_rows(&self, limit: usize, cx: &mut Context<'_, Self>) -> Div {
        let mut list = v_flex().gap_1().w_full();
        let entries = self.entries();
        if let Some(error) = self.selected_inventory().and_then(|i| i.issue.as_ref()) {
            list = list.child(
                div()
                    .text_sm()
                    .truncate()
                    .text_color(cx.theme().danger)
                    .child(error.clone()),
            );
        }
        if entries.is_empty() && self.home.inventories.loading() {
            return list.child(recent::placeholder(cx));
        }
        if entries.is_empty() {
            return list.child(div().py_4().child(tr(cx, "home.no-items")));
        }
        let time = recent::now();
        for item in entries.into_iter().take(limit) {
            list = list.child(self.quick_row(item, time, cx));
        }
        list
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

    fn quick_row(&self, item: Entry<'_>, time: u64, cx: &mut Context<'_, RootView>) -> AnyElement {
        let (owner, target) = match &item {
            Entry::Instance(i) => {
                return self.home_recent_row(i, time, cx).into_any_element();
            }
            Entry::World(instance, world) => (*instance, QuickTarget::World(world)),
            Entry::Server(instance, server, last) => (
                *instance,
                QuickTarget::Server(server, *last, self.server_detail(server, cx)),
            ),
        };
        let global = self.home.quick.tab == Tab::Recent;
        let shared = global
            && matches!(item, Entry::World(..))
            && self
                .home
                .inventories
                .shared(owner.location().working_directory());
        let hint = match (global, shared) {
            (false, _) => None,
            (_, true) => Some(tr(cx, "home.shared-world").to_owned()),
            _ => Some(format!(
                "{} · {}",
                owner.name(),
                recent::version_text(owner, cx)
            )),
        };
        let picker = |destination, busy| self.shared_world_button(owner, destination, busy, cx);
        if shared {
            return target.row(owner, hint, time, cx, picker);
        }
        target.row(owner, hint, time, cx, |destination, busy| {
            self.quick_button(owner, destination, busy, cx)
                .into_any_element()
        })
    }
}

fn saved_server<'a>(instance: &'a Instance, server: &'a Server) -> Entry<'a> {
    let last = instance.playtime().and_then(|t| {
        t.server_visits
            .get(&server.address.to_ascii_lowercase())
            .copied()
    });
    Entry::Server(instance, Cow::Borrowed(server), last)
}

type Visits<'a> = BTreeMap<&'a String, (&'a Instance, Option<&'a Server>, u64)>;

impl RootView {
    fn collect_visits<'a>(&'a self, instance: &'a Instance, visits: &mut Visits<'a>) {
        let Some(history) = instance.playtime() else {
            return;
        };
        if history.server_visits.is_empty() {
            return;
        }
        let servers = self.servers_for(instance);
        for (address, &last) in history.server_visits {
            let saved = servers
                .iter()
                .find(|s| s.address.eq_ignore_ascii_case(address))
                .copied();
            let candidate = (instance, saved, last);
            let visit = visits.entry(address).or_insert(candidate);
            *visit = std::cmp::max_by_key(candidate, *visit, |v| v.2);
        }
    }

    fn recent_entries(&self) -> Vec<Entry<'_>> {
        let mut entries = Vec::new();
        let mut roots = HashSet::new();
        let mut visits = BTreeMap::new();
        for instance in self.instances.entries() {
            let inventory = self
                .home
                .inventories
                .get(instance)
                .filter(|_| roots.insert(instance.location().working_directory()));
            entries.extend(
                inventory
                    .into_iter()
                    .flat_map(|i| &i.worlds)
                    .map(|world| Entry::World(instance, world)),
            );
            entries.push(Entry::Instance(instance));
            self.collect_visits(instance, &mut visits);
        }
        entries.extend(
            visits
                .into_iter()
                .map(|(address, (instance, saved, last))| {
                    Entry::Server(instance, server_or_address(saved, address), Some(last))
                }),
        );
        entries
    }
}

fn server_or_address<'a>(saved: Option<&'a Server>, address: &str) -> Cow<'a, Server> {
    saved.map(Cow::Borrowed).unwrap_or_else(|| {
        Cow::Owned(Server {
            name: address.to_owned(),
            address: address.to_owned(),
        })
    })
}

fn recent_viewport(rows: Div, scroll: ScrollHandle, cx: &App) -> Div {
    let base = cx.theme().background;
    let fade = -scroll.offset().y < scroll.max_offset().y;
    super::scroll_list(
        "home-recent-rows",
        rows.debug_selector(|| "home-recent-content".into()),
        scroll,
        cx,
    )
    .when(fade, |v| {
        v.child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(16.))
                .bg(axlauncher_ui::linear_gradient(
                    180.,
                    axlauncher_ui::linear_color_stop(base.opacity(0.), 0.),
                    axlauncher_ui::linear_color_stop(base.opacity(0.45), 1.),
                )),
        )
    })
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../tests/frontend/app/src/panel/home/quick.rs"]
mod tests;
