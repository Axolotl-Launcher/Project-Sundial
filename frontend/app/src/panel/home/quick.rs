// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Quick Play reads one inventory per selection, never while drawing a row.
use super::{
    RootView,
    recent::{self, Ago},
};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::{
    instance_model::Instance,
    launching::quick::{self, Destination, Inventory, World},
    settings::Server,
};
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Disableable, Div, FontWeight, Icon,
    IntoElement, ScrollableElement, SurfaceLevels, TagKind, Task, Window, div, h_flex, img,
    library, open_quiet_dialog, prelude::*, px, tag, v_flex,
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
    pub(super) inventory: Inventory,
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
        if self.page != crate::panel::shell::Page::Home {
            return;
        }
        self.load_pack_artwork(cx);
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
    pub(super) fn home_recent(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
        let mut tabs = h_flex()
            .gap_2()
            .w_full()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border);
        for (tab, label) in [
            (Tab::Recent, "home.recent.title"),
            (Tab::Worlds, "home.worlds"),
            (Tab::Servers, "home.servers"),
        ] {
            tabs = tabs.child(self.recent_tab(tab, label, cx));
        }
        let all = library::button("recent-all", library::Tone::Plain, cx)
            .label(tr(cx, "home.recent.all"))
            .icon(DesignIcon::ChevronRight)
            .on_click(cx.listener(|_, _, window, cx| open_all(window, cx)));
        let rows = self.quick_rows(recent::RECENT_LIMIT, window, cx);
        v_flex()
            .w_full()
            .max_w(px(620.))
            .gap_1()
            .child(tabs.child(div().flex_1()).child(all))
            .child(rows)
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
                cx.notify();
            }))
    }
    fn quick_rows(&self, limit: usize, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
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
            list = list.child(self.quick_row(item, time, window, cx));
        }
        list
    }
    fn quick_row(
        &self,
        item: Entry<'_>,
        time: u64,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let last = item
            .last()
            .map(|last| Ago::since(Some(last), time).text(cx));
        let (name, detail, kind, art, destination, busy) = match item {
            Entry::Instance(i) => {
                return self.home_recent_row(i, time, window, cx).into_any_element();
            }
            Entry::World(w) => (
                &w.name,
                mode(w, cx),
                "home.world",
                world_icon(w),
                Destination::world(&w.folder),
                w.busy,
            ),
            Entry::Server(s, _) => (
                &s.name,
                self.server_detail(s, cx),
                "home.server",
                Icon::new(DesignIcon::Server)
                    .size(px(22.))
                    .into_any_element(),
                Destination::server(&s.address),
                false,
            ),
        };
        let Some(target) = destination else {
            return div().child(name.clone()).into_any_element();
        };
        let id = format!("recent-{:?}", target.arguments());
        let group: axlauncher_ui::SharedString = id.clone().into();
        let play = self.quick_button(target, busy, cx);
        let identity = identity(name, kind, detail, cx);
        h_flex()
            .id(axlauncher_ui::ElementId::Name(id.into()))
            .group(group.clone())
            .gap_4()
            .px_3()
            .h(px(70.))
            .flex_shrink_0()
            .rounded(px(16.))
            .hover(|s| s.bg(SurfaceLevels::current(cx).raised.opacity(0.8)))
            .child(
                h_flex()
                    .size(px(48.))
                    .justify_center()
                    .bg(SurfaceLevels::current(cx).card)
                    .rounded(px(10.))
                    .overflow_hidden()
                    .child(art),
            )
            .child(identity)
            .children(last.map(|text| div().text_sm().child(text)))
            .child(
                div()
                    .invisible()
                    .group_hover(group, |s| s.visible())
                    .child(play),
            )
            .into_any_element()
    }
    pub(super) fn quick_button(
        &self,
        target: Destination,
        busy: bool,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Button {
        let instance = self.instances.selected();
        let path = instance.map(|i| i.location().directory().to_owned());
        let reason = if busy {
            Some("home.world-busy")
        } else if !instance.is_some_and(quick::supported) {
            Some("home.old-game")
        } else if instance.is_some_and(|i| self.launch_button_disabled(i, cx)) {
            Some("home.game-busy")
        } else {
            None
        };
        let action = if target.folder().is_some() {
            "home.enter"
        } else {
            "home.join"
        };
        library::button("quick-play", library::Tone::Strong, cx)
            .icon(DesignIcon::Play)
            .label(tr(cx, action))
            .tooltip(tr(cx, reason.unwrap_or(action)))
            .disabled(reason.is_some())
            .on_click(cx.listener(move |view, _, window, cx| {
                view.start_quick(path.as_deref(), target.clone(), window, cx);
            }))
    }
    fn start_quick(
        &mut self,
        path: Option<&std::path::Path>,
        target: Destination,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(path) = path.filter(|p| self.instances.is_selected(p)) else {
            return;
        };
        if axlauncher_ui::WindowExt::has_active_dialog(window, cx) {
            axlauncher_ui::WindowExt::close_dialog(window, cx);
        }
        self.launch_to(path, Some(target), window, cx);
    }
}

fn open_all(window: &mut Window, cx: &mut Context<'_, RootView>) {
    let view = cx.entity();
    let label = tr(cx, "home.recent.title");
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let rows = view.update(cx, |root, cx| root.quick_rows(usize::MAX, window, cx));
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
fn world_icon(world: &World) -> AnyElement {
    match &world.icon {
        Some(path) => img(path.clone()).size_full().into_any_element(),
        None => Icon::new(DesignIcon::Globe)
            .size(px(22.))
            .into_any_element(),
    }
}
fn mode(world: &World, cx: &App) -> String {
    let key = match world.mode {
        _ if world.hardcore => "home.hardcore",
        Some(0) => "home.survival",
        Some(1) => "home.creative",
        Some(2) => "home.adventure",
        Some(3) => "home.spectator",
        _ => "home.world",
    };
    let mut text = tr(cx, key).to_owned();
    if let Some(day) = world.day {
        text.push_str("  ·  ");
        text.push_str(&interpolate(
            tr(cx, "home.day"),
            &[("day", &day.to_string())],
        ));
    }
    text
}

fn identity(name: &str, kind: &'static str, detail: String, cx: &App) -> Div {
    let title = h_flex()
        .gap_2()
        .child(
            div()
                .truncate()
                .min_w_0()
                .font_weight(FontWeight::BOLD)
                .child(name.to_owned()),
        )
        .child(tag("kind", TagKind::Neutral, tr(cx, kind), cx));
    v_flex().flex_1().min_w_0().child(title).child(
        div()
            .truncate()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(detail),
    )
}
