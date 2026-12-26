// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Search and navigation for the persistent Minecraft catalog.

use axlauncher_core::desktop::launching::MinecraftVersionKind;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, AppContext, Context, DesignIcon, Disableable, Div, ElementId,
    Entity, Focusable, Icon, InputEvent, InputState, IntoElement, KeyDownEvent, Modifiers,
    ScrollStrategy, Scrollbar, SharedString, UniformListScrollHandle, Window, div, h_flex,
    library::{self, Tone},
    px, search_input, uniform_list, v_flex,
};

use super::{ProfileCreation, choices::category_key};
use crate::i18n::tr;
use axlauncher_ui::{Image, ImageFormat, Pixels, img};
use std::sync::{Arc, LazyLock};

static MEADOW: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../../assets/creation/meadow.svg").to_vec(),
    ))
});

pub(super) fn meadow(size: Pixels) -> AnyElement {
    img(MEADOW.clone())
        .size(size)
        .flex_shrink_0()
        .into_any_element()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Releases,
    Snapshots,
}

impl Filter {
    fn accepts(self, kind: MinecraftVersionKind) -> bool {
        match self {
            Self::All => true,
            Self::Releases => matches!(kind, MinecraftVersionKind::Release),
            Self::Snapshots => matches!(kind, MinecraftVersionKind::Snapshot),
        }
    }
}

pub(super) struct VersionBrowser {
    pub(super) search: Entity<InputState>,
    filter: Filter,
    rows: Vec<(SharedString, MinecraftVersionKind)>,
    scroll: UniformListScrollHandle,
}

impl ProfileCreation {
    pub(super) fn version_browser_state(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> VersionBrowser {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "instances.create.minecraft.search"))
        });
        cx.subscribe_in(&search, window, |form, _, event, window, cx| match event {
            InputEvent::Change => {
                form.filter_versions(cx);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => form.accept_search(window, cx),
            _ => {}
        })
        .detach();
        VersionBrowser {
            search,
            filter: Filter::All,
            rows: Vec::new(),
            scroll: UniformListScrollHandle::new(),
        }
    }
}

impl VersionBrowser {
    fn position(&self, selected: Option<&SharedString>) -> Option<usize> {
        self.rows.iter().position(|(id, _)| Some(id) == selected)
    }
}

impl ProfileCreation {
    pub(super) fn filter_versions(&mut self, cx: &App) {
        let Some(catalog) = &self.minecraft_catalog else {
            return;
        };
        if self.upgrading {
            return;
        }
        let browser = &mut self.versions;
        let query = browser.search.read(cx).value().trim().to_ascii_lowercase();
        browser.rows = catalog
            .entries()
            .filter(|(_, kind)| browser.filter.accepts(*kind))
            .filter(|(id, kind)| {
                query.is_empty()
                    || id.to_ascii_lowercase().contains(&query)
                    || tr(cx, category_key(*kind))
                        .to_ascii_lowercase()
                        .contains(&query)
            })
            .map(|(id, kind)| (id.to_owned().into(), kind))
            .collect();
        browser.scroll = UniformListScrollHandle::new();
        if query.is_empty()
            && let Some(index) = browser.position(self.minecraft.read(cx).selected_value())
        {
            browser
                .scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
    }

    pub(super) fn reveal_version(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let selected = self.minecraft.read(cx).selected_value();
        if selected.is_some() && self.versions.position(selected).is_none() {
            self.versions.filter = Filter::All;
            self.versions
                .search
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.filter_versions(cx);
        } else if let Some(index) = self.versions.position(selected) {
            self.versions
                .scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
        self.versions
            .search
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
    }

    fn accept_search(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let query = self.versions.search.read(cx).value();
        let rows = &self.versions.rows;
        let exact = rows
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(query.trim()));
        let current = self.minecraft.read(cx).selected_value();
        let selected = rows.iter().find(|(id, _)| Some(id) == current);
        if let Some((id, _)) = exact.or(selected).or_else(|| rows.first()) {
            self.choose_version(id.clone(), window, cx);
        }
    }

    fn version_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if event.keystroke.modifiers != Modifiers::none()
            || self.disabled()
            || !self.versions.search.read(cx).value().is_empty()
        {
            return;
        }
        let current = self
            .versions
            .position(self.minecraft.read(cx).selected_value());
        let Some(last) = self.versions.rows.len().checked_sub(1) else {
            return;
        };
        let next = match event.keystroke.key.as_str() {
            "up" => current.map_or(last, |i| i.saturating_sub(1)),
            "down" => current.map_or(0, |i| (i + 1).min(last)),
            _ => return,
        };
        if let Some((id, _)) = self.versions.rows.get(next) {
            self.choose_version(id.clone(), window, cx);
            cx.stop_propagation();
        }
    }

    fn choose_version(
        &mut self,
        id: SharedString,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.disabled() || self.manual {
            return;
        }
        if let Some(index) = self.versions.position(Some(&id)) {
            self.versions
                .scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
        if self.minecraft.read(cx).selected_value() == Some(&id) {
            cx.notify();
            return;
        }
        self.minecraft
            .update(cx, |picker, cx| picker.set_selected_value(&id, window, cx));
        self.load_loader_versions(window, cx);
    }

    pub(super) fn version_browser(&self, disabled: bool, cx: &mut Context<'_, Self>) -> Div {
        let input = search_input(&self.versions.search, false, disabled, cx)
            .id("creation-version-search")
            .aria_label(tr(cx, "instances.create.minecraft.search"))
            .cleanable(true);
        let mut filters = library::track(cx).w_full().flex_shrink_0();
        for (filter, key) in [
            (Filter::All, "library.all"),
            (Filter::Releases, "instances.create.minecraft.type.release"),
            (
                Filter::Snapshots,
                "instances.create.minecraft.type.snapshot",
            ),
        ] {
            filters = filters.child(
                library::choice(key, self.versions.filter == filter, cx)
                    .debug_selector(move || key.into())
                    .label(tr(cx, key))
                    .px_1()
                    .flex_1()
                    .disabled(disabled)
                    .on_click(cx.listener(move |form, _, _, cx| form.set_filter(filter, cx))),
            );
        }
        v_flex()
            .gap_2()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .debug_selector(|| "creation-version-search".into())
                    .capture_key_down(cx.listener(Self::version_key))
                    .child(input),
            )
            .child(filters)
            .child(self.version_list(cx))
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<'_, Self>) {
        self.versions.filter = filter;
        self.filter_versions(cx);
        cx.notify();
    }

    fn version_list(&self, cx: &mut Context<'_, Self>) -> Div {
        let area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .debug_selector(|| "creation-version-list".into());
        if self.versions.rows.is_empty() {
            return area
                .pt_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "library.no-results"));
        }
        let list = uniform_list(
            "creation-catalog",
            self.versions.rows.len(),
            cx.processor(|form, range: std::ops::Range<usize>, window, cx| {
                let show_category = window.viewport_size().width >= px(960.);
                range
                    .filter_map(|index| form.versions.rows.get(index))
                    .map(|(id, kind)| form.version_row(id.clone(), *kind, show_category, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.versions.scroll)
        .size_full();
        area.child(list).child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(Scrollbar::width())
                .child(Scrollbar::vertical(&self.versions.scroll).viewport_from_layout()),
        )
    }

    fn version_row(
        &self,
        id: SharedString,
        kind: MinecraftVersionKind,
        show_category: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let selected = self.minecraft.read(cx).selected_value() == Some(&id);
        let category = tr(cx, category_key(kind));
        let key = ElementId::Name(format!("creation-version-{id}").into());
        let tone = if selected { Tone::Strong } else { Tone::Plain };
        let row = h_flex()
            .w_full()
            .gap_2()
            .child(version_icon(kind, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .child(id.clone()),
            )
            .when(show_category, |row| {
                row.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(category),
                )
            })
            .child(div().size_4().when(selected, |slot| {
                slot.child(
                    Icon::new(DesignIcon::Check)
                        .size_4()
                        .text_color(cx.theme().primary),
                )
            }));
        library::button(key, tone, cx)
            .accessibility_label(format!("{id} · {category}"))
            .tooltip(format!("{id} · {category}"))
            .toggled(selected)
            .disabled(self.disabled())
            .tab_stop(false)
            .w_full()
            .px_2()
            .child(row)
            .on_click(cx.listener(move |form, _, window, cx| {
                form.choose_version(id.clone(), window, cx);
                form.versions
                    .search
                    .read(cx)
                    .focus_handle(cx)
                    .focus(window, cx);
            }))
            .into_any_element()
    }
}

fn version_icon(kind: MinecraftVersionKind, cx: &App) -> AnyElement {
    let icon = match kind {
        MinecraftVersionKind::Release => return meadow(px(20.)),
        MinecraftVersionKind::Snapshot => DesignIcon::Camera,
        MinecraftVersionKind::PreRelease | MinecraftVersionKind::ReleaseCandidate => {
            DesignIcon::Package
        }
        MinecraftVersionKind::OldAlpha | MinecraftVersionKind::OldBeta => DesignIcon::Clock,
        MinecraftVersionKind::Other => DesignIcon::Box,
    };
    Icon::new(icon)
        .size(px(20.))
        .text_color(cx.theme().muted_foreground)
        .into_any_element()
}
