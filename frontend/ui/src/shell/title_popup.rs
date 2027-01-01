// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use gpui_kit::prelude::FluentBuilder;

use crate::{
    ActiveTheme, App, Div, FontWeight, InteractiveElement as _, IntoElement, Palette,
    ParentElement, Pixels, SharedString, Styled, div, h_flex, px, tokens, v_flex,
};

const HEADER_INSET: Pixels = px(12.);
const HEADER_TEXT: Pixels = px(16.);
const HEADER_LINE: Pixels = px(24.);
const ROW_RADIUS: Pixels = tokens::MENU_ITEM_RADIUS;
const ROW_INSET: Pixels = px(12.);
const ROW_TEXT: Pixels = px(14.);
const ROW_LINE: Pixels = px(22.);
const ROW_DOT: Pixels = px(8.);
const DETAIL_TEXT: Pixels = px(12.);
const DETAIL_LINE: Pixels = px(18.);
const FOOTER_HEIGHT: Pixels = px(38.);
const FOOTER_RADIUS: Pixels = tokens::MENU_ITEM_RADIUS;

pub fn title_popup(width: Pixels, cx: &App) -> Div {
    crate::surfaces::menu_surface(cx)
        .w(width)
        .p(tokens::MENU_PADDING)
        .gap_1()
}

pub fn title_popup_header(title: impl Into<SharedString>, cx: &App) -> Div {
    h_flex().px(HEADER_INSET).pt_2().pb_1().gap_2().child(
        div()
            .text_size(HEADER_TEXT)
            .line_height(HEADER_LINE)
            .font_weight(FontWeight::BOLD)
            .text_color(cx.theme().foreground)
            .child(title.into()),
    )
}

pub fn title_popup_detail(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(DETAIL_TEXT)
        .line_height(DETAIL_LINE)
        .font_weight(tokens::INPUT_WEIGHT)
        .text_color(cx.theme().muted_foreground)
        .when(cx.theme().is_dark(), |detail| {
            let ink = cx.theme().foreground;
            detail.group_hover("title-popup-item", move |style| style.text_color(ink))
        })
        .child(text.into())
}

pub fn title_popup_row(selected: bool, cx: &App) -> Div {
    let hover = crate::SurfaceLevels::menu_hover(selected, cx);
    v_flex()
        .group("title-popup-item")
        .w_full()
        .p(ROW_INSET)
        .gap_1()
        .rounded(ROW_RADIUS)
        .when_some(
            crate::surfaces::choice_background(selected, false, cx),
            |row, fill| row.bg(fill),
        )
        .when(selected && cx.theme().is_dark(), |row| {
            row.text_color(cx.theme().accent_foreground)
        })
        .hover(move |style| style.bg(hover))
}

pub fn title_popup_row_name(dot: crate::Hsla, name: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .min_w_0()
        .flex_1()
        .gap_2()
        .child(div().size(ROW_DOT).flex_shrink_0().rounded_full().bg(dot))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(ROW_TEXT)
                .line_height(ROW_LINE)
                .font_weight(tokens::SELECT_WEIGHT)
                .text_color(cx.theme().foreground)
                .child(name.into()),
        )
}

pub fn title_popup_footer(label: impl Into<SharedString>, cx: &App) -> Div {
    let raised = crate::rgba(Palette::current(cx).colors().menu_hover);
    h_flex()
        .w_full()
        .h(FOOTER_HEIGHT)
        .justify_center()
        .rounded(FOOTER_RADIUS)
        .hover(move |style| style.bg(raised))
        .text_size(ROW_TEXT)
        .line_height(ROW_LINE)
        .font_weight(FontWeight::BOLD)
        .text_color(cx.theme().link)
        .child(label.into())
}

pub fn title_popup_empty(message: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .w_full()
        .pt_5()
        .pb_2()
        .justify_center()
        .text_size(ROW_TEXT)
        .line_height(ROW_LINE)
        .font_weight(tokens::INPUT_WEIGHT)
        .text_color(cx.theme().muted_foreground)
        .child(message.into())
}

pub fn title_popup_detail_line(start: impl IntoElement, end: impl IntoElement) -> Div {
    h_flex().justify_between().gap_3().child(start).child(end)
}
