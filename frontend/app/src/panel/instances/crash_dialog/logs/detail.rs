// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{ROW_HEIGHT, Reader, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, Context, DesignIcon, DialogFooter,
    Disableable, Div, Label, ScrollableElement, SharedString, SurfaceLevels, WeakEntity, Window,
    WindowExt, div, h_flex, library, motion, open_quiet_dialog, px, secondary_button, v_flex,
};
use axlauncher_ui::{Sizable, kit::component::clipboard::Clipboard};
use std::{cell::Cell, rc::Rc};

// Bound shaping work even if a log contains a whole document on one line.
const PAGE_BYTES: usize = 4096;

fn excerpt(line: &str, offset: usize) -> String {
    // Preserve normal timestamp and stream prefixes for matches near the start.
    let start = if offset <= 32 {
        0
    } else {
        line.floor_char_boundary(offset - 16)
    };
    let end = line.floor_char_boundary((start + 512).min(line.len()));
    let mut text = String::with_capacity(end - start + 6);
    if start > 0 {
        text.push('…');
    }
    text.push_str(&line[start..end]);
    if end < line.len() {
        text.push('…');
    }
    text
}

fn page_text(line: &str, page: usize) -> &str {
    let start = line.floor_char_boundary(page * PAGE_BYTES);
    let end = line.floor_char_boundary(((page + 1) * PAGE_BYTES).min(line.len()));
    &line[start..end]
}

fn context_button(reveal: impl Fn(&mut App) + 'static, cx: &App) -> Button {
    secondary_button("crash-context", false, cx)
        .label(tr(cx, "crash.context"))
        .on_click(move |_, window, cx| {
            window.close_dialog(cx);
            reveal(cx);
        })
}

fn line_number(index: usize, count: usize, cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .text_right()
        .w(px(7.5 * (count.ilog10() + 1) as f32))
        .text_color(cx.theme().muted_foreground)
        .child((index + 1).to_string())
}

impl Reader {
    pub(super) fn line(&self, row: usize, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let file = self.files.get(self.selected)?;
        let index = self.line_index(row)?;
        let lines = file.lines()?;
        let line = lines.get(index)?;
        let hit = self.matches.as_ref().and_then(|rows| rows.get(row));
        let highlight = if hit.is_some() {
            row == self.current
        } else {
            self.anchor == Some(index)
        };
        let offset = hit.map_or(0, |hit| hit.offset);
        let preview = excerpt(line, offset);
        let name = format!("{} · {} · {preview}", tr(cx, "crash.read-line"), index + 1);
        let label = Label::new(preview)
            .flex_1()
            .min_w_0()
            .truncate()
            .line_height(ROW_HEIGHT)
            .when(file.evidence() == Some(index), |label| {
                label.text_color(SurfaceLevels::current(cx).danger_text)
            })
            .when(hit.is_some(), |label| {
                label.highlights(self.input.read(cx).value().trim())
            });
        let text = h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .pr_3()
            .line_height(ROW_HEIGHT)
            .text_size(px(12.))
            .font_family(cx.theme().mono_font_family.clone())
            .when(highlight, |row| {
                row.bg(SurfaceLevels::current(cx).accent_soft)
            })
            .child(
                div()
                    .w(px(3.))
                    .h(px(16.))
                    .rounded_full()
                    .flex_shrink_0()
                    .when(highlight, |bar| bar.bg(cx.theme().primary)),
            )
            .child(line_number(index, lines.len(), cx))
            .child(label);
        Some(
            Button::new(("crash-log-line", index))
                .ghost()
                .w_full()
                .h(ROW_HEIGHT)
                .p_0()
                .accessibility_label(name)
                .child(text)
                .on_click(cx.listener(move |reader, _, window, cx| {
                    reader.detail(index, offset, window, cx)
                }))
                .into_any_element(),
        )
    }

    fn show_context(reader: &WeakEntity<Self>, index: usize, cx: &mut App) {
        if let Err(error) = reader.update(cx, |reader, cx| reader.show_context_at(index, cx)) {
            tracing::debug!(%error, "Log closed before showing context");
        }
    }

    fn detail(&self, index: usize, offset: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(file) = self.files.get(self.selected) else {
            return;
        };
        let Some(line) = file.lines().and_then(|lines| lines.get(index)) else {
            return;
        };
        let text = SharedString::from(line.to_owned());
        let title = format!("{}:{}", file.name(), index + 1);
        let reader = cx.weak_entity();
        let query = self.matches.as_ref().map(|_| self.input.read(cx).value());
        let page = Rc::new(Cell::new(
            line.ceil_char_boundary(offset + 1).saturating_sub(1) / PAGE_BYTES,
        ));
        open_quiet_dialog(window, cx, move |dialog, window, cx| {
            let reader = reader.clone();
            let footer = DialogFooter::new()
                .children(query.is_some().then_some(context_button(
                    move |cx| Self::show_context(&reader, index, cx),
                    cx,
                )))
                .child(
                    Clipboard::new("crash-copy-line")
                        .with_size(px(36.))
                        .label(tr(cx, "crash.copy-line"))
                        .value(text.clone()),
                );
            let size = window.viewport_size();
            let pages = text.len().div_ceil(PAGE_BYTES);
            let content = Label::new(page_text(&text, page.get()).to_owned())
                .selectable(true)
                .when_some(query.as_deref().map(str::trim), Label::highlights);
            let body = div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_sm()
                .child(
                    div()
                        .id(("crash-line-content", page.get()))
                        .max_h((size.height - px(260.)).max(px(80.)))
                        .overflow_y_scrollbar()
                        .child(content),
                );
            dialog
                .width((size.width - px(48.)).min(px(680.)))
                .title(title.clone())
                .child(
                    v_flex()
                        .gap_2()
                        .children((pages > 1).then(|| pager(&page, pages, cx)))
                        .child(motion::slide_pane(body, "crash-line-page", page.get())),
                )
                .footer(footer)
        });
    }
}

fn pager(page: &Rc<Cell<usize>>, pages: usize, cx: &App) -> Div {
    let index = page.get();
    let mut row = h_flex()
        .gap_2()
        .justify_end()
        .text_sm()
        .child(format!("{} / {pages}", index + 1));
    for (key, icon, next) in [
        (
            "library.previous",
            DesignIcon::ChevronLeft,
            index.checked_sub(1),
        ),
        (
            "library.next",
            DesignIcon::ChevronRight,
            (index + 1 < pages).then_some(index + 1),
        ),
    ] {
        let page = page.clone();
        row = row.child(
            library::icon_button(key, icon, tr(cx, key), cx)
                .disabled(next.is_none())
                .on_click(move |_, window, _| {
                    page.set(next.unwrap_or(index));
                    window.refresh();
                }),
        );
    }
    row
}

#[cfg(test)]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/logs/detail.rs"]
mod tests;
