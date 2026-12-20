// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The panel as the instance content page draws it, and its route into Discover.

use super::super::super::filters;
use super::super::selection::Selection;
use super::super::{ContentIndexDebug, inventory::PER_PAGE};
use super::rows::{RowContext, RowHandler, rows};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::content::{ContentEntry, RefreshOutcome, RemoteCoverage};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Context, DesignIcon, Disableable, IntoElement, Scrollbar, ScrollbarMode, Window,
    div, h_flex,
    library::{Tone, button},
    page_scroll, px, v_flex,
};
use axlauncher_ui::{AvailableSpace, ListRowKind, canvas, point, size};
use std::{rc::Rc, sync::Arc};

impl ContentIndexDebug {
    pub(super) fn render_page(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let indices = self.inventory.filtered(&self.entries, cx);
        let count = indices.len();
        let pages = count.div_ceil(PER_PAGE).max(1);
        let page = self.inventory.page.min(pages - 1);
        let summary = self.inventory_summary(&indices, window, cx);
        let visible = indices
            .into_iter()
            .skip(page * PER_PAGE)
            .take(PER_PAGE)
            .collect();
        let report = self.error.is_some()
            || self.working
            || self.files_busy
            || self.progress.is_some()
            || self.active.is_some()
            || self.instance.is_none()
            || self.terminal.is_some_and(|terminal| {
                !matches!(
                    terminal.outcome,
                    RefreshOutcome::Completed(RemoteCoverage::Complete | RemoteCoverage::Modrinth)
                )
            });
        let content = v_flex()
            .gap_2()
            .px(if window.viewport_size().width < px(920.) {
                px(16.)
            } else {
                px(28.)
            })
            .py_2()
            .on_key_down(cx.listener(|panel, event, window, cx| {
                filters::shortcut(event, &panel.inventory.input, window, cx)
            }))
            .child(self.inventory_tools(cx))
            .child(summary)
            .when(!self.selected.is_empty(), |v| {
                v.child(self.management_toolbar(cx))
            })
            .when(report, |v| v.child(self.status(cx)))
            .when(count == 0 && !report, |v| {
                v.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(cx, "library.no-results")),
                )
            })
            .child(self.rows(visible, cx))
            .when(count > 0, |v| {
                v.child(self.page_footer(page, pages, count, cx))
            });
        self.scrollable(
            page_scroll("instance-content-scroll", content)
                .track_scroll(&self.page_scroll)
                .without_scrollbar(),
        )
    }
    fn scrollable(&self, content: impl IntoElement) -> axlauncher_ui::Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(content)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .debug_selector(|| "content-index-scrollbar".into())
                    .w(Scrollbar::width())
                    .child(
                        Scrollbar::vertical(&self.page_scroll)
                            .viewport_from_layout()
                            .mode(ScrollbarMode::Always),
                    ),
            )
    }

    fn move_to_page(&mut self, next: Option<usize>, cx: &mut Context<'_, Self>) {
        if let Some(next) = next {
            self.inventory.page = next;
            self.page_scroll.set_offset(axlauncher_ui::Point::default());
            cx.notify();
        }
    }

    fn page_footer(
        &self,
        page: usize,
        pages: usize,
        count: usize,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Div {
        let range = interpolate(
            tr(cx, "library.range"),
            &[
                ("start", &(page * PER_PAGE + 1).to_string()),
                ("end", &((page + 1) * PER_PAGE).min(count).to_string()),
                ("count", &count.to_string()),
            ],
        );
        let mut row = h_flex()
            .w_full()
            .gap_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .flex_shrink_0()
            .child(range)
            .child(div().flex_1())
            .child(format!("{} / {pages}", page + 1));
        for (key, icon, next) in [
            (
                "library.previous",
                DesignIcon::ChevronLeft,
                page.checked_sub(1),
            ),
            (
                "library.next",
                DesignIcon::ChevronRight,
                (page + 1 < pages).then_some(page + 1),
            ),
        ] {
            row = row.child(
                button(key, Tone::Subtle, cx)
                    .debug_selector(move || key.into())
                    .icon(icon)
                    .disabled(next.is_none())
                    .accessibility_label(tr(cx, key))
                    .tooltip(tr(cx, key))
                    .w(px(32.))
                    .h(px(30.))
                    .px_0()
                    .on_click(cx.listener(move |panel, _, _, cx| panel.move_to_page(next, cx))),
            );
        }
        row
    }
}

pub(super) fn visible_rows(
    entries: Arc<[ContentEntry]>,
    indices: Vec<usize>,
    selected: Selection,
    busy: bool,
    action: Rc<RowHandler>,
) -> impl IntoElement {
    let height = ListRowKind::Content.height().unwrap_or_default();
    let height = height + px(8.);
    let total = height * indices.len();
    // The parent owns scrolling. Only materialize rows inside its current clip.
    canvas(
        move |bounds, window, cx| {
            let clip = window.content_mask().bounds;
            let start = ((clip.top() - bounds.top()) / height).floor() as usize;
            let end = ((clip.bottom() - bounds.top()) / height).ceil() as usize;
            let Some(slice) = indices.get(start..end.min(indices.len())) else {
                return Vec::new();
            };
            let context = RowContext {
                index: start,
                selected: &selected,
                busy,
                action: &action,
            };
            let mut visible = rows(
                slice.iter().filter_map(|i| entries.get(*i)),
                context,
                window,
                cx,
            );
            let space = size(
                AvailableSpace::Definite(bounds.size.width),
                AvailableSpace::Definite(height),
            );
            for (offset, row) in visible.iter_mut().enumerate() {
                row.layout_as_root(space, window, cx);
                row.prepaint_at(
                    point(bounds.left(), bounds.top() + height * (start + offset)),
                    window,
                    cx,
                );
            }
            visible
        },
        |_, visible, window, cx| {
            for mut row in visible {
                row.paint(window, cx);
            }
        },
    )
    .w_full()
    .flex_shrink_0()
    .h(total)
}
