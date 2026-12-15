// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Instance sections own a cancellable directory read and the current search.
use super::{RootView, filters};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::{
    events::DesktopEvents,
    instance_model::Instance,
    instance_queries::{BrowserItem, FolderLocation, InstanceFolder},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Div, Entity, InputEvent, InputState,
    IntoElement, Render, Task, UniformListScrollHandle, Window, div, h_flex,
    library::{self, Tone, button},
    motion, px, v_flex,
};

mod entries;
mod logs;
use logs::LogView;

const SECTIONS: [(Option<InstanceFolder>, DesignIcon, &str); 5] = [
    (None, DesignIcon::Box, "instances.content"),
    (
        Some(InstanceFolder::Files),
        DesignIcon::Folder,
        "library.files",
    ),
    (
        Some(InstanceFolder::Worlds),
        DesignIcon::Globe,
        "library.worlds",
    ),
    (
        Some(InstanceFolder::Screenshots),
        DesignIcon::Image,
        "library.screenshots",
    ),
    (
        Some(InstanceFolder::Logs),
        DesignIcon::ScrollText,
        "library.logs",
    ),
];

impl RootView {
    fn active_browser(&self, entry: &Instance, cx: &App) -> Option<&Entity<Browser>> {
        self.library
            .browser
            .as_ref()
            .filter(|panel| panel.read(cx).matches(entry))
    }

    pub(in crate::panel) fn detail_sections(
        &self,
        entry: &Instance,
        compact: bool,
        cx: &Context<'_, Self>,
    ) -> Div {
        let current = self
            .active_browser(entry, cx)
            .map(|panel| panel.read(cx).origin);
        let mut row = h_flex().w_full().gap_1();
        for (folder, icon, key) in SECTIONS {
            let active = current == folder;
            let location = folder.map(|section| FolderLocation::new(entry, section));
            let item = section_button(active, key, icon, compact, cx);
            row = row.child(Self::section_action(item, location, cx));
        }
        row
    }

    fn section_action(
        item: Button,
        location: Option<FolderLocation>,
        cx: &Context<'_, Self>,
    ) -> Button {
        item.on_click(
            cx.listener(move |view, _, window, cx| {
                view.select_section(location.clone(), window, cx)
            }),
        )
    }

    fn select_section(
        &mut self,
        location: Option<FolderLocation>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let events = self.events.clone();
        self.library.browser =
            location.map(|location| cx.new(|cx| Browser::new(location, events, window, cx)));
        cx.notify();
    }

    pub(in crate::panel) fn instance_section(&self, entry: &Instance, cx: &App) -> AnyElement {
        let browser = self.active_browser(entry, cx);
        let current = browser.map(|panel| panel.read(cx).origin);
        let index = SECTIONS
            .iter()
            .position(|(section, _, _)| *section == current)
            .unwrap_or_default();
        let surface = match browser {
            Some(panel) => panel.clone().into_any_element(),
            None => self.content_index.clone().into_any_element(),
        };
        motion::slide_section(
            v_flex().flex_1().min_h_0().w_full().child(surface),
            "instance-section",
            index,
        )
        .into_any_element()
    }
}

fn section_button(
    active: bool,
    key: &'static str,
    icon: DesignIcon,
    compact: bool,
    cx: &App,
) -> Button {
    let tone = if active { Tone::Subtle } else { Tone::Plain };
    button(key, tone, cx)
        .icon(icon)
        .label(tr(cx, key))
        .toggled(active)
        .debug_selector(move || key.into())
        .when(compact, |b| b.px_2())
}

pub(super) struct Browser {
    origin: InstanceFolder,
    location: FolderLocation,
    events: DesktopEvents,
    input: Entity<InputState>,
    items: Vec<BrowserItem>,
    visible: Vec<usize>,
    scroll: UniformListScrollHandle,
    loading: Option<Task<()>>,
    error: Option<String>,
    log: Option<Entity<LogView>>,
}

impl Browser {
    fn matches(&self, entry: &Instance) -> bool {
        self.location.matches(entry)
    }

    fn new(
        location: FolderLocation,
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "browser.search")));
        cx.subscribe(&input, Self::search_changed).detach();
        let mut panel = Self {
            origin: location.section(),
            location,
            events,
            input,
            items: vec![],
            visible: vec![],
            scroll: UniformListScrollHandle::new(),
            loading: None,
            error: None,
            log: None,
        };
        panel.refresh(cx);
        panel
    }

    fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        let reply = self.location.list(&self.events);
        self.items.clear();
        self.visible.clear();
        self.error = None;
        self.loading = Some(cx.spawn(async move |panel, cx| {
            let result = reply.await;
            panel
                .update(cx, |panel, cx| panel.loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Instance directory closed"));
        }));
        cx.notify();
    }

    fn loaded(
        &mut self,
        result: Result<Vec<BrowserItem>, axlauncher_core::desktop::instance_queries::BrowseError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.loading = None;
        match result {
            Ok(entries) => self.items = entries,
            Err(error) => self.error = Some(error.to_string()),
        }
        self.filter(cx);
        if self.origin == InstanceFolder::Logs {
            self.restore_log(cx);
        }
    }

    fn search_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.filter(cx);
            self.filter_log(cx);
        }
    }

    fn filter(&mut self, cx: &mut Context<'_, Self>) {
        let term = self.input.read(cx).value().trim().to_lowercase();
        self.visible = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| term.is_empty() || item.name().to_lowercase().contains(&term))
            .map(|(i, _)| i)
            .collect();
        self.scroll = UniformListScrollHandle::new();
        cx.notify();
    }

    fn navigate(
        &mut self,
        location: FolderLocation,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.location = location;
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.refresh(cx);
    }

    fn show_folder(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let reply = self.location.show(&self.events);
        cx.spawn_in(window, async move |_, cx| {
            reply
                .await
                .unwrap_or_else(|error| Self::report_folder_error(cx, &error.to_string()));
        })
        .detach();
    }

    fn report_folder_error(cx: &mut axlauncher_ui::AsyncWindowContext, message: &str) {
        use axlauncher_ui::{NotificationType, WindowExt, quiet_toast};
        if let Err(error) = cx.update(|window, cx| {
            window.push_notification(
                quiet_toast(NotificationType::Error, message.to_owned(), cx),
                cx,
            )
        }) {
            tracing::debug!(%error,"Instance window closed");
        }
    }

    fn up(
        parent: FolderLocation,
        cx: &Context<'_, Self>,
    ) -> impl Fn(&axlauncher_ui::ClickEvent, &mut Window, &mut App) + use<> {
        let panel = cx.weak_entity();
        move |_, window, cx| {
            panel
                .update(cx, |panel, cx| panel.navigate(parent.clone(), window, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Directory closed"))
        }
    }
    fn toolbar(&self, cx: &Context<'_, Self>) -> Div {
        let back = self
            .location
            .parent()
            .filter(|_| self.location.section() == InstanceFolder::Files)
            .map(|parent| {
                button("browser-parent", Tone::Subtle, cx)
                    .icon(DesignIcon::ArrowUp)
                    .debug_selector(|| "browser-parent".into())
                    .tooltip(tr(cx, "browser.parent"))
                    .accessibility_label(tr(cx, "browser.parent"))
                    .on_click(Self::up(parent, cx))
            });
        let refresh = button("browser-refresh", Tone::Subtle, cx)
            .icon(DesignIcon::RefreshCw)
            .tooltip(tr(cx, "content-index.refresh"))
            .accessibility_label(tr(cx, "content-index.refresh"))
            .on_click(cx.listener(|panel, _, _, cx| panel.refresh(cx)));
        let open = button("browser-show", Tone::Normal, cx)
            .icon(DesignIcon::FolderOpen)
            .label(tr(cx, "library.folder"))
            .on_click(cx.listener(|panel, _, window, cx| panel.show_folder(window, cx)));
        library::tools(cx)
            .children(back)
            .child(filters::search(&self.input, "browser.search", cx))
            .child(refresh)
            .child(open)
    }

    fn summary(&self, cx: &App) -> Div {
        let count = interpolate(
            tr(cx, "browser.count"),
            &[("count", &self.visible.len().to_string())],
        );
        let path = self.location.breadcrumb();
        h_flex()
            .w_full()
            .gap_2()
            .flex_shrink_0()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().min_w_0().flex_1().truncate().child(path))
            .child(count)
    }

    fn empty_key(&self) -> &'static str {
        if self.items.is_empty() {
            empty_message(self.origin)
        } else {
            "library.no-results"
        }
    }
    fn body(&self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        if self.loading.is_some() {
            return entries::skeleton(self.origin, cx).into_any_element();
        }
        if let Some(error) = &self.error {
            return div()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(error.clone())
                .into_any_element();
        }
        if self.visible.is_empty() {
            let key = self.empty_key();
            return v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .text_color(cx.theme().muted_foreground)
                .child(axlauncher_ui::Icon::new(DesignIcon::FolderOpen).size(px(36.)))
                .child(tr(cx, key))
                .into_any_element();
        }
        if self.origin == InstanceFolder::Logs {
            return self.log_layout(window, cx).into_any_element();
        }
        self.entry_list(window, cx).into_any_element()
    }
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let compact = window.viewport_size().width < px(920.);
        v_flex()
            .id("instance-browser")
            .debug_selector(|| "instance-browser".into())
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_3()
            .px(if compact { px(16.) } else { px(28.) })
            .py_2()
            .on_key_down(cx.listener(|panel, event, window, cx| {
                filters::shortcut(event, &panel.input, window, cx)
            }))
            .child(self.toolbar(cx))
            .child(self.summary(cx))
            .child(self.body(window, cx))
    }
}

fn empty_message(section: InstanceFolder) -> &'static str {
    match section {
        InstanceFolder::Files => "browser.empty-folder",
        InstanceFolder::Worlds => "browser.empty-worlds",
        InstanceFolder::Screenshots => "browser.empty-shots",
        InstanceFolder::Logs => "browser.empty-logs",
    }
}
