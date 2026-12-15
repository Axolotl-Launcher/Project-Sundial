// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, BrowserItem, InstanceFolder};
use crate::{byte_size::byte_size, i18n::tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, FontWeight, Icon, IntoElement, Render,
    Scrollbar, SharedString, Task, UniformListScrollHandle, Window, div, h_flex,
    library::{self, Tone, button},
    px, uniform_list, v_flex,
};

pub(super) struct LogView {
    item: BrowserItem,
    lines: Vec<SharedString>,
    scroll: UniformListScrollHandle,
    error: Option<String>,
    loading: Option<Task<()>>,
}

impl Browser {
    pub(super) fn restore_log(&mut self, cx: &mut Context<'_, Self>) {
        let previous = self.log.as_ref().map(|log| log.read(cx).file_name());
        let visible = || self.visible.iter().filter_map(|i| self.items.get(*i));
        let preferred = visible()
            .find(|item| Some(item.name()) == previous)
            .or_else(|| visible().next())
            .cloned();
        self.log = None;
        if let Some(item) = preferred {
            self.select_log(&item, cx);
        }
    }

    pub(super) fn filter_log(&mut self, cx: &mut Context<'_, Self>) {
        if self.origin != InstanceFolder::Logs {
            return;
        }
        let selected = self
            .visible
            .iter()
            .filter_map(|i| self.items.get(*i))
            .any(|item| self.selected_log(item, cx));
        if !selected {
            self.restore_log(cx);
        }
    }
    pub(super) fn select_log(&mut self, item: &BrowserItem, cx: &mut Context<'_, Self>) {
        self.log = Some(cx.new(|cx| LogView::new(item.clone(), &self.events, cx)));
        cx.notify();
    }

    pub(super) fn selected_log(&self, item: &BrowserItem, cx: &App) -> bool {
        self.origin == InstanceFolder::Logs
            && self
                .log
                .as_ref()
                .is_some_and(|log| log.read(cx).file_name() == item.name())
    }

    pub(super) fn log_item(&self, item: &BrowserItem, cx: &App) -> Div {
        let active = self.selected_log(item, cx);
        let fg = if active {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        h_flex()
            .h_full()
            .px_3()
            .gap_2()
            .child(
                Icon::new(DesignIcon::ScrollText)
                    .size(px(16.))
                    .text_color(fg),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(item.name().to_owned()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(byte_size(item.size().unwrap_or_default())),
                    ),
            )
    }
}

impl LogView {
    fn file_name(&self) -> &str {
        self.item.name()
    }

    fn new(item: BrowserItem, events: &super::DesktopEvents, cx: &mut Context<'_, Self>) -> Self {
        let reply = item.log_preview(events);
        let task = cx.spawn(async move |view, cx| {
            let result = reply.await;
            view.update(cx, |view, cx| view.loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Log preview closed"));
        });
        Self {
            item,
            lines: vec![],
            error: None,
            scroll: UniformListScrollHandle::new(),
            loading: Some(task),
        }
    }

    fn loaded(
        &mut self,
        result: Result<String, axlauncher_core::desktop::instance_queries::BrowseError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.loading = None;
        match result {
            Ok(text) => {
                self.lines = text
                    .lines()
                    .map(|line| SharedString::from(line.to_owned()))
                    .collect()
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn heading(&self, cx: &Context<'_, Self>) -> Div {
        let path = self.item.path();
        let reveal = button("show-log", Tone::Plain, cx)
            .icon(DesignIcon::FolderOpen)
            .accessibility_label(tr(cx, "content-index.reveal"))
            .tooltip(tr(cx, "content-index.reveal"))
            .on_click(move |_, _, cx| cx.reveal_path(&path));
        h_flex()
            .px_3()
            .py_1()
            .gap_2()
            .bg(library::surface(cx))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .text_sm()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.item.name().to_owned()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.item.modified()),
            )
            .child(reveal)
    }

    fn body(&self, cx: &Context<'_, Self>) -> AnyElement {
        if let Some(error) = &self.error {
            return div()
                .p_3()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(error.clone())
                .into_any_element();
        }
        if self.loading.is_some() {
            return axlauncher_ui::Skeleton::new()
                .w_full()
                .h(px(80.))
                .into_any_element();
        }
        if self.lines.is_empty() {
            return div()
                .p_3()
                .text_sm()
                .child(tr(cx, "browser.empty-log"))
                .into_any_element();
        }
        let list = uniform_list(
            "log-lines",
            self.lines.len(),
            cx.processor(|view, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|idx| view.line(idx, cx)).collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(Scrollbar::width())
                    .child(Scrollbar::vertical(&self.scroll).viewport_from_layout()),
            )
            .into_any_element()
    }

    fn line(&self, index: usize, cx: &App) -> Option<AnyElement> {
        let line = self.lines.get(index)?;
        let color = if line.contains("ERROR") || line.contains("FATAL") {
            cx.theme().danger
        } else if line.contains("WARN") {
            cx.theme().warning
        } else {
            cx.theme().foreground
        };
        let text = line.clone();
        Some(
            div()
                .id(("log-line", index))
                .w_full()
                .px_3()
                .h(px(22.))
                .line_height(px(22.))
                .truncate()
                .text_xs()
                .font_family("monospace")
                .text_color(color)
                .child(line.clone())
                .tooltip(move |window, cx| axlauncher_ui::quiet_tooltip(text.clone(), window, cx))
                .into_any_element(),
        )
    }
}

impl Render for LogView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .debug_selector(|| "log-preview".into())
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(14.))
            .bg(cx.theme().title_bar)
            .child(self.heading(cx))
            .child(self.body(cx))
    }
}
