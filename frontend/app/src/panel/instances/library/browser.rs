// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::screenshot_images::Thumbnails;
use super::{RootView, filters};
use crate::i18n::tr;
use axlauncher_core::desktop::{
    content::ResourceKind,
    events::DesktopEvents,
    instance_model::Instance,
    instance_queries::{BrowserItem, FolderLocation, InstanceFolder},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Div, Entity, InputEvent, InputState,
    IntoElement, Render, Task, UniformListScrollHandle, Window, div, h_flex,
    library::{Tone, button},
    motion, px, v_flex,
};

mod entries;
mod file_row;
mod files;
mod logs;
mod preview;
mod schematics;
mod toolbar;
use logs::LogView;
use schematics::SelectKind;
struct OpenSchematic(std::path::PathBuf);
impl axlauncher_ui::EventEmitter<OpenSchematic> for Browser {}
impl axlauncher_ui::EventEmitter<files::FileRequest> for Browser {}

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
            .map(|panel| panel.read(cx).origin)
            .filter(|section| *section != InstanceFolder::Schematics);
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

    fn browser_schematic(
        &mut self,
        _: &Entity<Browser>,
        request: &OpenSchematic,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.show_schematic(request.0.clone(), window, cx);
    }

    pub(in crate::panel) fn select_section(
        &mut self,
        location: Option<FolderLocation>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let events = self.events.clone();
        self.library.browser = location.map(|location| {
            let editable = self
                .content_instance()
                .and_then(|id| self.content_instance_entry(id))
                .and_then(Instance::content_instance)
                .is_some();
            let browser = cx.new(|cx| Browser::new(location, events, editable, window, cx));
            cx.subscribe_in(&browser, window, Self::browser_schematic)
                .detach();
            cx.subscribe_in(&browser, window, Self::switch_kind)
                .detach();
            Self::subscribe_files(&browser, window, cx);
            browser
        });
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
    selection: files::Selection,
    busy: bool,
    editable: bool,
    focus: axlauncher_ui::FocusHandle,
    scroll: UniformListScrollHandle,
    loading: Option<Task<()>>,
    error: Option<String>,
    log: Option<Entity<LogView>>,
    thumbnails: Option<Entity<Thumbnails>>,
}

impl Browser {
    fn matches(&self, entry: &Instance) -> bool {
        self.location.matches(entry)
    }

    fn new(
        location: FolderLocation,
        events: DesktopEvents,
        editable: bool,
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
            selection: files::Selection::default(),
            busy: false,
            editable,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            loading: None,
            error: None,
            log: None,
            thumbnails: None,
        };
        panel.refresh(cx);
        panel
    }

    fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        let reply = self.location.list(&self.events);
        self.thumbnails =
            (self.location.section() == InstanceFolder::Screenshots).then(|| Thumbnails::new(cx));
        self.items.clear();
        self.visible.clear();
        self.selection = files::Selection::default();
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
        if !matches!(event, InputEvent::Change) {
            return;
        }
        self.filter(cx);
        if self.visible.is_empty() && self.thumbnails.is_some() {
            self.thumbnails = Some(Thumbnails::new(cx));
        }
        self.filter_log(cx);
    }

    fn filter(&mut self, cx: &mut Context<'_, Self>) {
        self.selection = files::Selection::default();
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

    fn browser_key(
        &mut self,
        event: &axlauncher_ui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.file_shortcut(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        filters::shortcut(event, &self.input, window, cx)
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
            .track_focus(&self.focus)
            .debug_selector(|| "instance-browser".into())
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_3()
            .px(if compact { px(16.) } else { px(28.) })
            .py_2()
            .on_key_down(cx.listener(Self::browser_key))
            .child(self.toolbar(cx))
            .child(self.summary(cx))
            .child(self.body(window, cx))
    }
}

fn empty_message(section: InstanceFolder) -> &'static str {
    match section {
        InstanceFolder::Files => "browser.empty-folder",
        InstanceFolder::Schematics => "workshop.empty",
        InstanceFolder::Worlds => "browser.empty-worlds",
        InstanceFolder::Screenshots => "browser.empty-shots",
        InstanceFolder::Logs => "browser.empty-logs",
    }
}
