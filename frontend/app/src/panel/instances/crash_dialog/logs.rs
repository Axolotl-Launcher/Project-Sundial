// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A virtualized reader for the failed attempt's captured logs.

use super::{share, tr};
use axlauncher_core::desktop::diagnostics::{LogPreview, RunReport};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, ClipboardItem, Context, DesignIcon, Disableable, Div,
    Entity, Focusable, Icon, InputEvent, InputState, NotificationType, QuietMenuItem, Render,
    ScrollStrategy, Scrollbar, SharedString, UniformListScrollHandle, Window, WindowExt, div,
    h_flex, library, px, quiet_dropdown, quiet_toast, quiet_tooltip, search_input,
    secondary_button, uniform_list, v_flex,
};
use std::sync::Arc;

struct File {
    name: String,
    lines: Vec<SharedString>,
    evidence: Option<usize>,
}

impl From<LogPreview> for File {
    fn from(log: LogPreview) -> Self {
        Self {
            name: log.name,
            lines: log
                .text
                .lines()
                .map(|line| SharedString::from(line.to_owned()))
                .collect(),
            evidence: log.evidence_line.and_then(|line| line.checked_sub(1)),
        }
    }
}

pub(super) struct Reader {
    report: Option<Arc<RunReport>>,
    files: Vec<File>,
    selected: usize,
    input: Entity<InputState>,
    searching: bool,
    visible: Vec<usize>,
    scroll: UniformListScrollHandle,
    loading: bool,
}

impl Reader {
    pub(super) fn new(
        report: Arc<RunReport>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut reader = Self::empty(window, cx);
        reader.report = Some(report.clone());
        let task = cx.background_spawn(async move {
            report.log_previews().into_iter().map(File::from).collect()
        });
        cx.spawn(async move |view, cx| {
            let files = task.await;
            view.update(cx, |view, cx| view.loaded(files, cx))
                .unwrap_or_else(
                    |error| tracing::debug!(%error, "Crash guide closed before logs were ready"),
                );
        })
        .detach();
        reader
    }

    fn empty(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "crash.search")));
        cx.subscribe(&input, |this, _, event, cx| this.input_changed(event, cx))
            .detach();
        Self {
            report: None,
            files: Vec::new(),
            selected: 0,
            input,
            searching: false,
            visible: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            loading: true,
        }
    }

    fn placeholder(&self, body: Div, cx: &App) -> Div {
        if self.loading {
            body.child(axlauncher_ui::Skeleton::new().w_full().h(px(80.)))
        } else {
            body.child(tr(cx, "browser.empty-logs"))
        }
    }

    fn input_changed(&mut self, event: &InputEvent, cx: &mut Context<'_, Self>) {
        if matches!(event, InputEvent::Change) {
            self.filter(cx);
        }
    }

    fn loaded(&mut self, files: Vec<File>, cx: &mut Context<'_, Self>) {
        self.selected = files.iter().position(|f| f.evidence.is_some()).unwrap_or(0);
        self.files = files;
        self.loading = false;
        self.filter(cx);
    }

    fn filter(&mut self, cx: &mut Context<'_, Self>) {
        let Some(file) = self.files.get(self.selected) else {
            cx.notify();
            return;
        };
        let query = if self.searching {
            self.input.read(cx).value().trim().to_lowercase()
        } else {
            String::new()
        };
        self.visible.clear();
        self.visible
            .extend(file.lines.iter().enumerate().filter_map(|(i, line)| {
                (query.is_empty() || line.to_lowercase().contains(&query)).then_some(i)
            }));
        if !query.is_empty() {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        } else if let Some(index) = file.evidence {
            self.scroll.scroll_to_item(index, ScrollStrategy::Center);
        } else {
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    fn picker(&self, file: &File, cx: &Context<'_, Self>) -> AnyElement {
        let view = cx.weak_entity();
        let names = self
            .files
            .iter()
            .map(|f| f.name.clone())
            .collect::<Vec<_>>();
        let selected = self.selected;
        let trigger = secondary_button("crash-source", false, cx)
            .icon(DesignIcon::ChevronDown)
            .label(file.name.clone());
        if names.len() == 1 {
            return div()
                .truncate()
                .text_sm()
                .child(file.name.clone())
                .into_any_element();
        }
        quiet_dropdown(trigger, Anchor::TopLeft, false, move |menu, _, _| {
            source_menu(menu, &names, selected, &view)
        })
    }

    fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.searching = !self.searching;
        if self.searching {
            self.input.read(cx).focus_handle(cx).focus(window, cx);
        }
        self.filter(cx);
    }

    fn toolbar(&self, file: &File, cx: &Context<'_, Self>) -> Div {
        let search = library::icon_button(
            "crash-search",
            DesignIcon::Search,
            tr(cx, "crash.search"),
            cx,
        )
        .on_click(cx.listener(|reader, _, window, cx| reader.toggle_search(window, cx)));
        let copy = library::icon_button("crash-copy", DesignIcon::Copy, tr(cx, "crash.copy"), cx)
            .disabled(self.visible.is_empty())
            .on_click(cx.listener(|reader, _, window, cx| {
                let text = reader.visible_text();
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                window.push_notification(
                    quiet_toast(
                        NotificationType::Info,
                        tr(cx, "crash.copied").to_owned(),
                        cx,
                    ),
                    cx,
                );
            }));
        h_flex()
            .gap_1()
            .flex_shrink_0()
            .child(div().flex_1().min_w_0().child(self.picker(file, cx)))
            .child(search)
            .child(copy)
    }

    fn visible_text(&self) -> String {
        let Some(file) = self.files.get(self.selected) else {
            return String::new();
        };
        let lines = self
            .visible
            .iter()
            .filter_map(|&i| file.lines.get(i))
            .map(|s| s.as_ref())
            .collect::<Vec<&str>>();
        <[_]>::join(&lines, "\n")
    }

    fn lines(&self, cx: &Context<'_, Self>) -> Div {
        let area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .py_2();
        if self.visible.is_empty() {
            return area.child(div().px_3().child(tr(cx, "library.no-results")));
        }
        let list = uniform_list(
            "crash-log-lines",
            self.visible.len(),
            cx.processor(|reader, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|row| reader.line(row, cx)).collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        area.child(list).child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(Scrollbar::width())
                .child(Scrollbar::vertical(&self.scroll).viewport_from_layout()),
        )
    }

    fn line(&self, row: usize, cx: &App) -> Option<AnyElement> {
        let file = self.files.get(self.selected)?;
        let index = *self.visible.get(row)?;
        let line = file.lines.get(index)?.clone();
        let hit = Some(index) == file.evidence;
        let number = div()
            .text_color(cx.theme().muted_foreground)
            .child((index + 1).to_string());
        Some(
            h_flex()
                .id(("crash-log-line", index))
                .w_full()
                .min_w_0()
                .gap_3()
                .px_3()
                .h(px(24.))
                .line_height(px(24.))
                .text_size(px(12.))
                .font_family(cx.theme().mono_font_family.clone())
                .when(hit, |line| {
                    line.bg(cx.theme().accent).text_color(cx.theme().danger)
                })
                .child(number)
                .child(div().flex_1().min_w_0().truncate().child(line.clone()))
                .tooltip(move |window, cx| quiet_tooltip(line.clone(), window, cx))
                .into_any_element(),
        )
    }
}

fn source_menu(
    mut menu: axlauncher_ui::QuietMenu,
    names: &[String],
    selected: usize,
    view: &axlauncher_ui::WeakEntity<Reader>,
) -> axlauncher_ui::QuietMenu {
    for (i, name) in names.iter().enumerate() {
        let view = view.clone();
        menu = menu.item(
            QuietMenuItem::new(name.clone())
                .checked(i == selected)
                .on_click(move |_, cx| select_source(&view, i, cx)),
        );
    }
    menu
}

fn select_source(view: &axlauncher_ui::WeakEntity<Reader>, i: usize, cx: &mut App) {
    if let Err(error) = view.update(cx, |reader, cx| {
        reader.selected = i;
        reader.filter(cx);
    }) {
        tracing::debug!(%error, "Log picker closed");
    }
}

impl Render for Reader {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let body = v_flex()
            .size_full()
            .min_w_0()
            .gap_2()
            .debug_selector(|| "crash-reader".into());
        let Some(file) = self.files.get(self.selected) else {
            return self.placeholder(body, cx);
        };
        body.child(self.toolbar(file, cx))
            .when(self.searching, |body| {
                body.child(search_input(&self.input, true, false, cx))
            })
            .child(self.lines(cx))
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(DesignIcon::ShieldCheck).size(px(15.)))
                    .child(div().flex_1().min_w_0().child(tr(cx, "crash.local")))
                    .children(
                        self.report.as_ref().map(|report| {
                            share::mclogs_button(report.clone(), file.name.clone(), cx)
                        }),
                    ),
            )
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/logs.rs"]
mod tests;
