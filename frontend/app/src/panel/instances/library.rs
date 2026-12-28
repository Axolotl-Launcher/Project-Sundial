// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Instance library, grouped by registered game directory.
use super::{RootView, filters, instance_row, loader_kind, loader_label};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, Entity, InputEvent, InputState,
    IntoElement, Label, PageLayout, Window, card_loader, div, h_flex, list_meta, motion,
    page_scroll, v_flex,
};
use std::collections::BTreeMap;

mod artwork;
mod artwork_cache;
mod banner;
mod browser;
mod cards;
mod cube_cover;
mod recovery;
pub(super) mod screenshot_images;
mod settings;
mod toolbar;
mod wallpapers;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Sort {
    #[default]
    Recent,
    Name,
    Played,
}

#[derive(Default)]
struct Filters {
    loader: Option<String>,
    version: Option<String>,
    group: Option<String>,
    favorites: bool,
    grouped: bool,
    list: bool,
    sort: Sort,
}

pub(in crate::panel) struct Library {
    input: Entity<InputState>,
    filters: Filters,
    browser: Option<Entity<browser::Browser>>,
    art: artwork_cache::Artwork,
    wallpapers: wallpapers::Gallery,
    scroll: axlauncher_ui::ScrollHandle,
}

impl RootView {
    fn version_line(entry: &Instance, cx: &App) -> Div {
        let kind = loader_kind(entry);
        h_flex()
            .gap_4()
            .min_w_0()
            .child(card_loader(kind, loader_label(kind), cx))
            .children(
                entry
                    .game()
                    .and_then(|game| game.base())
                    .map(|v| list_meta(Some(DesignIcon::Tag.into()), v.to_owned(), cx)),
            )
    }

    pub(in crate::panel) fn new_library(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Library {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "library.search")));
        cx.subscribe(&input, Self::library_search_changed).detach();
        cx.on_release(|root, cx| root.library.art.clear(cx))
            .detach();
        Library {
            input,
            filters: Filters::default(),
            browser: None,
            art: artwork_cache::Artwork::default(),
            wallpapers: wallpapers::Gallery::new(cx),
            scroll: axlauncher_ui::ScrollHandle::new(),
        }
    }
}

impl Library {
    fn group(&self, entry: &Instance, search: &str, cx: &App) -> Option<String> {
        let f = &self.filters;
        if f.loader
            .as_deref()
            .is_some_and(|v| v != super::loader_kind(entry))
            || f.version
                .as_deref()
                .is_some_and(|v| Some(v) != entry.game().and_then(|g| g.base()))
            || (!search.is_empty() && !entry.name().to_lowercase().contains(search))
        {
            return None;
        }
        let group = group_name(entry, cx);
        if f.group.as_ref().is_some_and(|v| v != &group) {
            return None;
        }
        Some(if f.grouped { group } else { String::new() })
    }

    fn groups<'a>(
        &self,
        entries: impl Iterator<Item = &'a Instance>,
        cx: &App,
    ) -> BTreeMap<String, Vec<&'a Instance>> {
        let mut groups = BTreeMap::<String, Vec<_>>::new();
        let search = self.input.read(cx).value().trim().to_lowercase();
        let f = &self.filters;
        for (group, entry) in
            entries.filter_map(|entry| Some((self.group(entry, &search, cx)?, entry)))
        {
            groups.entry(group).or_default().push(entry);
        }
        for entries in groups.values_mut() {
            match f.sort {
                Sort::Recent => entries.sort_by_key(|e| std::cmp::Reverse(e.play_history().1)),
                Sort::Played => entries.sort_by_key(|e| std::cmp::Reverse(e.play_history().0)),
                Sort::Name => entries.sort_by_cached_key(|e| e.name().to_lowercase()),
            }
        }
        groups
    }
}

fn group_name(entry: &Instance, cx: &App) -> String {
    entry.location().label(tr(cx, "settings.workspace.label"))
}

impl RootView {
    pub(in crate::panel) fn refresh_library_language(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.library.input.update(cx, |field, cx| {
            field.set_placeholder(tr(cx, "library.search"), window, cx)
        });
        self.library.filters.group = None;
    }

    fn library_search_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.library_changed(cx);
        }
    }

    fn library_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.library
            .scroll
            .set_offset(axlauncher_ui::Point::default());
        cx.notify();
    }

    pub(in crate::panel) fn render_instances(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let entries = self
            .instances
            .entries()
            .filter(|entry| !self.library.filters.favorites || self.favorite(entry));
        let groups = self.library.groups(entries, cx);
        let count = groups.values().map(Vec::len).sum();
        let layout = PageLayout::new(window);
        let width = f32::from(layout.content_width());
        let mut body = v_flex().w_full().gap_3().flex_shrink_0();
        for (group, entries) in groups {
            let id = format!("library-group:{group}");
            let title = (!group.is_empty()).then(|| Label::new(group).id(id).text_sm());
            body = body
                .children(title)
                .child(self.library_group(entries, width, cx));
        }
        let empty = if self.instances.entries().next().is_none() {
            "instances.empty"
        } else {
            "library.no-results"
        };
        let content = self.library_content(layout, body, count, empty, cx);
        v_flex()
            .id("instances")
            .size_full()
            .min_h_0()
            .on_key_down(cx.listener(|view, event, window, cx| {
                filters::shortcut(event, &view.library.input, window, cx)
            }))
            .child(self.library_header(count, window, cx))
            .child(
                page_scroll("instance-library-scroll", content).track_scroll(&self.library.scroll),
            )
            .into_any_element()
    }

    fn library_content(
        &self,
        layout: PageLayout,
        body: Div,
        count: usize,
        empty: &'static str,
        cx: &Context<'_, Self>,
    ) -> Div {
        let mode = &self.library.filters;
        layout
            .body()
            .gap_3()
            .children(self.instances.issues().enumerate().map(|(index, issue)| {
                Label::new(issue.to_string())
                    .id(("library-issue", index))
                    .text_xs()
                    .text_color(cx.theme().danger)
            }))
            .when(count == 0, |list| {
                list.child(Label::new(tr(cx, empty)).text_color(cx.theme().muted_foreground))
            })
            .child(motion::slide_section(
                body,
                "library-layout",
                usize::from(!mode.list)
                    + 2 * usize::from(mode.grouped)
                    + 4 * usize::from(mode.favorites),
            ))
    }

    fn library_group(
        &self,
        entries: Vec<&Instance>,
        width: f32,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        if self.library.filters.list {
            return v_flex()
                .w_full()
                .flex_shrink_0()
                .rounded_xl()
                .overflow_hidden()
                .children(
                    entries
                        .iter()
                        .enumerate()
                        .map(|(index, entry)| self.render_instance(index, entry, cx)),
                );
        }
        let columns = ((width / 313.).floor() as u16).max(1);
        let mut grid = div()
            .w_full()
            .grid()
            .grid_cols(columns)
            .gap_3()
            .flex_shrink_0();
        for entry in entries {
            grid = grid.child(self.instance_tile(entry, cx));
        }
        grid
    }

    pub(in crate::panel) fn reset_instance_browser(&mut self) {
        self.library.browser = None;
    }

    pub(super) fn open_tile(
        &mut self,
        path: &std::path::Path,
        settings: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.select_instance(path.to_owned(), cx);
        let Some(entry) = self
            .instances
            .selected()
            .filter(|entry| entry.location().directory() == path)
        else {
            return;
        };
        if settings || entry.content_instance().is_none() {
            self.open_instance_settings(path, window, cx);
            return;
        }
        self.show_instance_content(entry.id(), window, cx);
    }
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../tests/frontend/app/src/panel/instances/library.rs"]
mod tests;
