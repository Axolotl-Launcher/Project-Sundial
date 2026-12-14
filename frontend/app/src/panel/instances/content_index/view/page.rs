// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The panel as the instance content page draws it, and its route into Discover.

use super::super::selection::Selection;
use super::rows::{RowContext, RowHandler, rows};
use axlauncher_core::desktop::content::ContentEntry;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{AvailableSpace, ListRowKind, canvas, point, size};
use axlauncher_ui::{
    Context, DesignIcon, IntoElement, Scrollbar, ScrollbarMode, Window, detail_toolbar_surface,
    div, tonal_button, v_flex,
};
use std::{rc::Rc, sync::Arc};

use crate::i18n::tr;

use super::super::{BrowseContent, ContentIndexDebug};

impl ContentIndexDebug {
    /// The instance page layout: the tools band edge to edge above the status and table.
    pub(super) fn render_page(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let content = v_flex()
            .id("instance-content-scroll")
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .child(
                detail_toolbar_surface(cx)
                    .child(self.toolbar(cx))
                    .child(self.management_toolbar(cx)),
            )
            .child(
                v_flex()
                    .flex_shrink_0()
                    .px_6()
                    .py_3()
                    .gap_3()
                    .child(
                        div()
                            .debug_selector(|| "content-index-status".into())
                            .flex_shrink_0()
                            .child(self.status(cx)),
                    )
                    .children(self.table(window, cx)),
            );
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

    /// Opens Discover bound to this instance, from the instance page only.
    pub(super) fn browse_button(
        &self,
        cx: &mut Context<'_, Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.debug_surface {
            return None;
        }
        Some(
            tonal_button("content-index-browse", self.instance.is_none(), cx)
                .icon(DesignIcon::Compass)
                .label(tr(cx, "content-cart.browse"))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(BrowseContent))),
        )
    }
}

pub(super) fn visible_rows(
    entries: Arc<[ContentEntry]>,
    selected: Selection,
    busy: bool,
    action: Rc<RowHandler>,
) -> impl IntoElement {
    let height = ListRowKind::Content.height().unwrap_or_default();
    let total = height * entries.len();
    // The parent owns scrolling. Only materialize rows inside its current clip.
    canvas(
        move |bounds, window, cx| {
            let clip = window.content_mask().bounds;
            let start = ((clip.top() - bounds.top()) / height).floor() as usize;
            let end = ((clip.bottom() - bounds.top()) / height).ceil() as usize;
            let Some(slice) = entries.get(start..end.min(entries.len())) else {
                return Vec::new();
            };
            let context = RowContext {
                index: start,
                selected: &selected,
                busy,
                action: &action,
            };
            let mut visible = rows(slice, context, window, cx);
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
