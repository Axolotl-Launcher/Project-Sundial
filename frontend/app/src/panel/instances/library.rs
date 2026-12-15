// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Instance library, grouped by registered game directory.
use super::{RootView, filters, instance_row};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, Div, Entity, InputEvent, InputState, IntoElement, Label,
    ScrollableElement, Window, div, h_flex, library, motion, px, v_flex,
};
use std::collections::BTreeMap;

mod artwork;
mod banner;
mod browser;
mod cards;
mod settings;
mod toolbar;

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
    creating: bool,
    browser: Option<Entity<browser::Browser>>,
    art: artwork::Artwork,
    scroll: axlauncher_ui::ScrollHandle,
}

impl RootView {
    pub(in crate::panel) fn new_library(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Library {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "library.search")));
        cx.subscribe(&input, Self::library_search_changed).detach();
        Library {
            input,
            filters: Filters::default(),
            creating: false,
            browser: None,
            art: artwork::Artwork::new(cx),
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
        let width = f32::from(window.viewport_size().width);
        let mut body = v_flex().w_full().gap_3().flex_shrink_0();
        for (group, entries) in groups {
            body = body
                .children((!group.is_empty()).then(|| Label::new(group).text_sm()))
                .child(self.library_group(entries, width, window, cx));
        }
        let empty = if self.instances.entries().next().is_none() {
            "instances.empty"
        } else {
            "library.no-results"
        };
        self.library_page(body, width, count, empty, cx)
    }

    fn library_page(
        &self,
        body: Div,
        width: f32,
        count: usize,
        empty: &'static str,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let mode = &self.library.filters;
        v_flex()
            .id("instances")
            .size_full()
            .min_h_0()
            .px(if width < 900. { px(16.) } else { px(28.) })
            .py_3()
            .gap_3()
            .on_key_down(cx.listener(|view, event, window, cx| {
                filters::shortcut(event, &view.library.input, window, cx)
            }))
            .child(self.library_heading(width, cx))
            .child(self.library_filters(width, cx))
            .child(self.library_sort(count, width, cx))
            .child(
                v_flex()
                    .id("instance-library-scroll")
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .overflow_y_scroll()
                    .track_scroll(&self.library.scroll)
                    .vertical_scrollbar(&self.library.scroll)
                    .when(self.library.creating, |v| {
                        v.child(self.profile_creation.clone())
                    })
                    .children(self.instances.issues().map(|issue| {
                        Label::new(issue.to_string())
                            .text_xs()
                            .text_color(cx.theme().danger)
                    }))
                    .when(count == 0, |list| {
                        list.child(
                            Label::new(tr(cx, empty)).text_color(cx.theme().muted_foreground),
                        )
                    })
                    .child(motion::slide_section(
                        body,
                        "library-layout",
                        usize::from(mode.list)
                            + 2 * usize::from(mode.grouped)
                            + 4 * usize::from(mode.favorites),
                    )),
            )
            .into_any_element()
    }

    fn library_group(
        &self,
        entries: Vec<&Instance>,
        width: f32,
        window: &mut Window,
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
        let columns = (((width - 120.) / 313.).floor() as u16).max(1);
        let mut grid = div()
            .w_full()
            .grid()
            .grid_cols(columns)
            .gap_3()
            .flex_shrink_0();
        for entry in entries {
            grid = grid.child(self.instance_tile(entry, window, cx));
        }
        grid
    }

    pub(in crate::panel) fn reset_instance_browser(&mut self) {
        self.library.browser = None;
    }

    fn render_instance(
        &self,
        index: usize,
        entry: &Instance,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let directory = entry.location().directory();
        let selected = self.instances.is_selected(directory);
        let row = instance_row::row(
            entry,
            instance_row::RowState {
                index,
                selected,
                launch: self.launches.get(directory),
                has_report: self.has_crash_report(directory),
                availability: instance_row::Availability {
                    changing_folder: self.instance_folder_is_busy(directory),
                    launch_pending: self.account_selection_pending(cx)
                        || self.java_write_pending(entry, cx),
                },
            },
            cx,
            Self::row_listener(entry.location().directory().to_path_buf(), cx),
        );
        v_flex()
            .child(row)
            .when(selected, |v| v.child(self.row_tools(entry, cx)))
    }

    fn open_tile(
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

    fn row_tools(&self, entry: &Instance, cx: &mut Context<'_, Self>) -> Div {
        let path = entry.location().directory().to_owned();
        let settings = library::button("instance-list-settings", library::Tone::Normal, cx)
            .icon(axlauncher_ui::DesignIcon::Settings)
            .label(tr(cx, "navigation.settings"))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.open_instance_settings(&path, window, cx)
            }));
        h_flex()
            .py_2()
            .px_4()
            .gap_2()
            .children(self.instance_content_button(entry, cx))
            .child(settings)
            .children(self.render_instance_export(entry, cx))
    }
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../tests/frontend/app/src/panel/instances/library.rs"]
mod tests;
