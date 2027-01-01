// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{ActiveTheme, App, Div, Styled, div, px, v_flex};
use gpui_kit::prelude::FluentBuilder as _;

const DIVIDER_HEIGHT: crate::Pixels = px(16.);
const RAISED_TOP: crate::Pixels = px(16.);
const RAISED_BOTTOM: crate::Pixels = px(14.);
const RAISED_INSET: crate::Pixels = px(28.);
const DETAIL_TOP: crate::Pixels = px(14.);
const DETAIL_BOTTOM: crate::Pixels = px(12.);
const DETAIL_START: crate::Pixels = px(20.);
const DETAIL_END: crate::Pixels = px(24.);
const ROW_GAP: crate::Pixels = px(12.);
const HEADER_INSET: crate::Pixels = px(24.);
const HEADER_GAP: crate::Pixels = px(14.);
const HEADER_TITLE_TEXT: crate::Pixels = px(20.);
const HEADER_TITLE_LINE: crate::Pixels = px(26.);
const HEADER_META_GAP: crate::Pixels = px(14.);

pub fn toolbar_surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .flex_shrink_0()
        .gap(ROW_GAP)
        .pt(RAISED_TOP)
        .pb(RAISED_BOTTOM)
        .px(RAISED_INSET)
        .when(!cx.theme().is_dark(), |surface| {
            surface.bg(cx.theme().background)
        })
}

pub fn detail_toolbar_surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .flex_shrink_0()
        .gap(ROW_GAP)
        .pt(DETAIL_TOP)
        .pb(DETAIL_BOTTOM)
        .pl(DETAIL_START)
        .pr(DETAIL_END)
        .when(!cx.theme().is_dark(), |surface| {
            surface.bg(cx.theme().background)
        })
        .border_b_1()
        .border_color(cx.theme().border)
}

pub fn detail_header_surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .flex_shrink_0()
        .gap(HEADER_GAP)
        .pt(RAISED_TOP)
        .px(HEADER_INSET)
        .when(!cx.theme().is_dark(), |surface| {
            surface.bg(cx.theme().background)
        })
}

pub fn detail_header_title(
    title: impl Into<crate::SharedString>,
    meta: impl IntoIterator<Item = Div>,
    cx: &App,
) -> Div {
    use crate::ParentElement as _;
    v_flex()
        .min_w_0()
        .gap_1p5()
        .child(
            div()
                .truncate()
                .text_size(HEADER_TITLE_TEXT)
                .line_height(HEADER_TITLE_LINE)
                .font_weight(crate::tokens::ACTION_WEIGHT)
                .text_color(cx.theme().foreground)
                .child(title.into()),
        )
        .child(crate::h_flex().gap(HEADER_META_GAP).children(meta))
}

pub fn toolbar_divider(cx: &App) -> Div {
    div()
        .w_px()
        .h(DIVIDER_HEIGHT)
        .flex_shrink_0()
        .bg(cx.theme().border)
}
