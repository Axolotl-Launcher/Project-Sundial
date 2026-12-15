// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared geometry for the launcher's top-level pages.

use crate::prelude::*;
use crate::{ActiveTheme, App, Div, FontWeight, Pixels, Window, div, h_flex, px, tokens, v_flex};

const COMPACT_WIDTH: Pixels = px(900.);
const TITLE_SIZE: Pixels = px(25.);
const COMPACT_TITLE_SIZE: Pixels = px(20.);
pub(crate) const SEARCH_HEIGHT: Pixels = px(52.);

#[derive(Clone, Copy)]
pub struct PageLayout {
    width: Pixels,
}

impl PageLayout {
    pub fn new(window: &Window) -> Self {
        Self {
            width: window.viewport_size().width,
        }
    }

    pub fn inset(self) -> Pixels {
        if self.width < COMPACT_WIDTH {
            px(16.)
        } else {
            px(28.)
        }
    }

    pub fn content_width(self) -> Pixels {
        self.width - tokens::SIDEBAR_WIDTH - self.inset() * 2.
    }

    /// Keep the title on the first line even when the controls wrap.
    pub fn header(self, title: &'static str, tools: Div, cx: &App) -> Div {
        let title = div()
            .debug_selector(|| "page-title".into())
            .flex_shrink_0()
            .text_size(if self.width < COMPACT_WIDTH {
                COMPACT_TITLE_SIZE
            } else {
                TITLE_SIZE
            })
            .line_height(tokens::TAB_HEIGHT)
            .font_weight(FontWeight::BOLD)
            .text_color(cx.theme().foreground)
            .child(title);
        let row = h_flex()
            .debug_selector(|| "page-heading".into())
            .w_full()
            .items_start()
            .gap_5()
            .child(title)
            .child(tools.flex_1().min_w_0().min_h(tokens::TAB_HEIGHT));
        v_flex()
            .w_full()
            .flex_shrink_0()
            .px(self.inset())
            .pt_4()
            .pb_3()
            .gap_3()
            .child(row)
    }

    /// Search, filters and ordering stay above the scrolling collection.
    pub fn catalog_header(
        self,
        title: &'static str,
        tools: Div,
        filters: Div,
        order: Div,
        cx: &App,
    ) -> Div {
        self.header(title, tools, cx)
            .child(filters.min_h(SEARCH_HEIGHT))
            .child(order.min_h(tokens::CONTROL_HEIGHT))
    }

    /// Place inside the scroll viewport so the scrollbar stays at the window edge.
    pub fn body(self) -> Div {
        v_flex()
            .debug_selector(|| "page-body".into())
            .w_full()
            .flex_shrink_0()
            .px(self.inset())
            .pb_4()
    }
}
