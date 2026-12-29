// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{File, Lines, Matches, ROW_HEIGHT, Reader, UniformListScrollHandle, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, AppContext, Button, Context, DesignIcon, Disableable, Div, Focusable, InputEvent,
    Modifiers, ScrollStrategy, Task, Window, compact_secondary_button, div, h_flex, library, point,
    px, search_input,
};
use std::sync::Arc;

fn background_filter(lines: Arc<Lines>, query: String, cx: &App) -> Task<Matches> {
    // Coalesce quick edits before starting an expensive full scan. Dropping
    // the old task during the delay also drops the pending search.
    let pause = lines.debounce_filter().then(|| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(65))
    });
    cx.background_spawn(async move {
        if let Some(pause) = pause {
            pause.await;
        }
        lines.matches(&query)
    })
}

fn reset_horizontal(scroll: &UniformListScrollHandle) {
    let state = scroll.0.borrow();
    let handle = &state.base_handle;
    handle.set_offset(point(px(0.), handle.offset().y));
}

fn row_visible(scroll: &UniformListScrollHandle, row: usize) -> bool {
    let state = scroll.0.borrow();
    let Some(size) = state.last_item_size else {
        return false;
    };
    let top = -state.base_handle.offset().y;
    state.deferred_scroll_to_item.is_none()
        && ROW_HEIGHT * row >= top
        && ROW_HEIGHT * (row + 1) <= top + size.item.height
}

fn log_closed(error: impl std::fmt::Display) {
    tracing::debug!(%error, "Log reader closed");
}

impl Reader {
    pub(super) fn input_changed(&mut self, event: &InputEvent, cx: &mut Context<'_, Self>) {
        match event {
            InputEvent::Change => self.filter(cx),
            InputEvent::PressEnter { shift, .. } => self.step_match(*shift, cx),
            _ => {}
        }
    }

    pub(in super::super) fn focus_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.files.is_empty() {
            return;
        }
        self.guide_tab.set(0);
        if !self.searching {
            self.searching = true;
            self.filter(cx);
            window.refresh();
        }
        self.input.update(cx, |input, cx| {
            input.set_placeholder(tr(cx, "crash.search"), window, cx);
            input.focus_handle(cx).focus(window, cx);
            input.select_all(window, cx);
        });
    }

    pub(in super::super) fn close_search(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if !self.searching {
            return false;
        }
        self.searching = false;
        self.filter(cx);
        true
    }

    pub(super) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.close_search(cx) {
            window.refresh();
        } else {
            self.focus_search(window, cx);
        }
    }

    pub(super) fn active_scroll(&self) -> &UniformListScrollHandle {
        let (scroll, selected) = if self.matches.is_some() {
            (&self.filtered_scroll, Some(self.current))
        } else {
            (&self.scroll, self.anchor.map(|hit| hit.line))
        };
        // The split view and the compact view have different heights. Ask for
        // a non-strict reveal only if the user was still looking at this row.
        if let Some(index) = selected.filter(|row| row_visible(scroll, *row)) {
            scroll.scroll_to_item(index, ScrollStrategy::Center);
        }
        scroll
    }

    pub(super) fn scroll_to_anchor(&self) {
        reset_horizontal(&self.scroll);
        if let Some(hit) = self.anchor {
            self.scroll
                .scroll_to_item_strict(hit.line, ScrollStrategy::Center);
        } else {
            self.scroll.scroll_to_bottom();
        }
    }

    pub(super) fn filter(&mut self, cx: &mut Context<'_, Self>) {
        // Dropping the previous task keeps late results out of a new file or query.
        self.filter_task = None;
        self.copied = None;
        self.matches = None;
        self.current = 0;
        cx.notify();
        let Some(file) = self.files.get(self.selected) else {
            return;
        };
        let input = self.input.read(cx).value();
        let query = if self.searching { input.trim() } else { "" };
        if query.is_empty() {
            return;
        }
        let query = query.to_lowercase();
        let Some(lines) = file.lines().cloned() else {
            return;
        };
        reset_horizontal(&self.filtered_scroll);
        self.filtered_scroll
            .scroll_to_item_strict(0, ScrollStrategy::Top);
        if lines.small_enough_for_live_filter() {
            self.matches = Some(lines.matches(&query));
            return;
        }
        let work = background_filter(lines, query, cx);
        self.filter_task = Some(cx.spawn(async move |reader, cx| {
            let matches = work.await;
            reader
                .update(cx, |reader, cx| reader.filtered(matches, cx))
                .unwrap_or_else(log_closed);
        }));
    }

    fn filtered(&mut self, matches: Matches, cx: &mut Context<'_, Self>) {
        self.matches = Some(matches);
        self.filter_task = None;
        cx.notify();
    }

    fn step_match(&mut self, previous: bool, cx: &mut Context<'_, Self>) {
        let Some(count) = self
            .matches
            .as_ref()
            .map(|matches| matches.hits.len())
            .filter(|&n| n > 0)
        else {
            return;
        };
        self.current = if previous {
            (self.current + count - 1) % count
        } else {
            (self.current + 1) % count
        };
        reset_horizontal(&self.filtered_scroll);
        self.filtered_scroll
            .scroll_to_item(self.current, ScrollStrategy::Center);
        cx.notify();
    }

    pub(super) fn show_match(&mut self, cx: &mut Context<'_, Self>) -> bool {
        let Some(hit) = self
            .matches
            .as_ref()
            .and_then(|matches| matches.hits.get(self.current))
        else {
            return false;
        };
        self.anchor = Some(*hit);
        self.close_search(cx);
        self.scroll_to_anchor();
        true
    }

    pub(super) fn row_count(&self) -> usize {
        if self.filter_task.is_some() {
            return 0;
        }
        self.matches.as_ref().map_or_else(
            || {
                self.files
                    .get(self.selected)
                    .and_then(File::lines)
                    .map_or(0, |lines| lines.len())
            },
            |matches| matches.hits.len(),
        )
    }

    pub(super) fn line_index(&self, row: usize) -> Option<usize> {
        match &self.matches {
            Some(matches) => matches.hits.get(row).map(|hit| hit.line),
            None => (row < self.row_count()).then_some(row),
        }
    }

    pub(super) fn copy_visible(&mut self, cx: &mut Context<'_, Self>) {
        if self.row_count() == 0 {
            return;
        }
        cx.write_to_clipboard(axlauncher_ui::ClipboardItem::new_string(
            self.visible_text(),
        ));
        let delay = cx
            .background_executor()
            .timer(std::time::Duration::from_secs(2));
        self.copied = Some(cx.spawn(async move |reader, cx| {
            delay.await;
            reader
                .update(cx, Self::clear_confirmation)
                .unwrap_or_else(log_closed);
        }));
        cx.notify();
    }

    fn clear_confirmation(&mut self, cx: &mut Context<'_, Self>) {
        self.copied = None;
        cx.notify();
    }

    pub(super) fn visible_text(&self) -> String {
        let Some(source) = self.files.get(self.selected).and_then(File::lines) else {
            return String::new();
        };
        if self.filter_task.is_some() {
            return String::new();
        }
        let Some(matches) = &self.matches else {
            return source.unfiltered();
        };
        let mut lines = matches.hits.iter().filter_map(|hit| source.get(hit.line));
        let mut text = lines.next().unwrap_or_default().to_owned();
        for line in lines {
            text.push('\n');
            text.push_str(line);
        }
        text
    }

    fn match_button(count: usize, status: String, cx: &Context<'_, Self>) -> Button {
        let action = tr(cx, "crash.context");
        let shortcut = if Modifiers::secondary_key(cx).platform {
            "Cmd+Enter"
        } else {
            "Ctrl+Enter"
        };
        compact_secondary_button("crash-match-count", count == 0, cx)
            .debug_selector(|| "crash-match-count".into())
            .min_w(px(48.))
            .h(px(28.))
            .accessibility_label(format!("{action} · {status}"))
            .label(status)
            .tooltip(format!("{action} · {shortcut}"))
            .on_click(cx.listener(|reader, _, window, cx| {
                reader.show_match(cx);
                window.refresh();
            }))
    }

    pub(super) fn search_bar(&self, cx: &Context<'_, Self>) -> Div {
        let mut row = h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .px_1()
            .pb_1()
            .flex_shrink_0()
            .child(
                div()
                    .debug_selector(|| "crash-filter-input".into())
                    .min_w_0()
                    .flex_1()
                    .child(search_input(&self.input, true, false, cx).cleanable(true)),
            );
        let (count, status) = if let Some(matches) = &self.matches {
            let count = matches.hits.len();
            let current = (self.current + 1).min(count);
            (count, format!("{current} / {count}"))
        } else if self.filter_task.is_some() {
            (0, "…".to_owned())
        } else {
            return row;
        };
        row = row.child(Self::match_button(count, status, cx));
        for (id, icon, label, previous, key) in [
            (
                "crash-previous",
                DesignIcon::ChevronUp,
                "crash.previous",
                true,
                "Shift+Enter",
            ),
            (
                "crash-next",
                DesignIcon::ChevronDown,
                "crash.next",
                false,
                "Enter",
            ),
        ] {
            let label = tr(cx, label);
            row = row.child(
                library::icon_button(id, icon, label, cx)
                    .tooltip(format!("{label} · {key}"))
                    .size(px(28.))
                    .rounded(px(8.))
                    .disabled(count < 2)
                    .on_click(cx.listener(move |reader, _, _, cx| reader.step_match(previous, cx))),
            );
        }
        row
    }
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/logs/search.rs"]
mod tests;
