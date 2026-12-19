// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The surface and rows of the popups that open under the title bar's tools.

use gpui_kit::prelude::FluentBuilder;

use crate::{
    ActiveTheme, App, Div, FontWeight, InteractiveElement as _, IntoElement, Palette,
    ParentElement, Pixels, SharedString, Styled, div, h_flex, px, rgb, tokens, v_flex,
};

const POPUP_RADIUS: Pixels = px(18.);
const POPUP_INSET: Pixels = px(8.);
const HEADER_INSET: Pixels = px(12.);
const HEADER_TEXT: Pixels = px(16.);
const HEADER_LINE: Pixels = px(24.);
const ROW_RADIUS: Pixels = px(12.);
const ROW_INSET: Pixels = px(12.);
const ROW_TEXT: Pixels = px(14.);
const ROW_LINE: Pixels = px(22.);
const ROW_DOT: Pixels = px(8.);
const DETAIL_TEXT: Pixels = px(12.);
const DETAIL_LINE: Pixels = px(18.);
const FOOTER_HEIGHT: Pixels = px(38.);
const FOOTER_RADIUS: Pixels = px(10.);

/// The floating surface under a title bar tool, `width` logical pixels wide.
pub fn title_popup(width: Pixels, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    v_flex()
        .w(width)
        .p(POPUP_INSET)
        .gap_1()
        .rounded(POPUP_RADIUS)
        .bg(rgb(colors.card))
        .border_1()
        .border_color(cx.theme().border)
        .text_color(cx.theme().foreground)
        .shadow(colors.menu_elevation())
}

/// The popup's heading with trailing facts such as a count and a rate.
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

/// Muted supporting text inside a title popup.
pub fn title_popup_detail(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(DETAIL_TEXT)
        .line_height(DETAIL_LINE)
        .font_weight(tokens::INPUT_WEIGHT)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A row surface that lifts on hover; `selected` keeps it lifted.
pub fn title_popup_row(selected: bool, cx: &App) -> Div {
    let raised = rgb(Palette::current(cx).colors().toolbar);
    v_flex()
        .w_full()
        .p(ROW_INSET)
        .gap_1()
        .rounded(ROW_RADIUS)
        .when(selected, |row| row.bg(raised))
        .hover(move |style| style.bg(raised))
}

/// The row's leading state dot beside its name.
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

/// A centered accent action that closes the popup's list.
pub fn title_popup_footer(label: impl Into<SharedString>, cx: &App) -> Div {
    let raised = rgb(Palette::current(cx).colors().toolbar);
    h_flex()
        .w_full()
        .h(FOOTER_HEIGHT)
        .justify_center()
        .rounded(FOOTER_RADIUS)
        .hover(move |style| style.bg(raised))
        .text_size(ROW_TEXT)
        .line_height(ROW_LINE)
        .font_weight(FontWeight::BOLD)
        .text_color(cx.theme().primary)
        .child(label.into())
}

/// The message a title popup shows when it has no rows.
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

/// Places a value at the end of a detail line.
pub fn title_popup_detail_line(start: impl IntoElement, end: impl IntoElement) -> Div {
    h_flex().justify_between().gap_3().child(start).child(end)
}
