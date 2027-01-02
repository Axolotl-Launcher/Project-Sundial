// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    ActiveTheme, App, Div, ElementId, InteractiveElement, Label, Palette, ParentElement,
    SharedString, Stateful, Styled, div, h_flex, rgb, tokens,
};

pub fn code_tag(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let colors = Palette::active(cx);
    h_flex()
        .id(id)
        .items_center()
        .min_w_0()
        .max_w_full()
        .min_h(tokens::TAG_HEIGHT)
        .px(tokens::TAG_INSET)
        .rounded(tokens::TAG_RADIUS)
        .bg(rgb(colors.tag))
        .child(
            Label::new(value)
                .min_w_0()
                .whitespace_normal()
                .font_family(tokens::TAG_COUNT_FONT_FAMILY)
                .text_size(tokens::TAG_TEXT)
                .line_height(tokens::TAG_HEIGHT)
                .font_weight(tokens::INPUT_WEIGHT)
                .text_color(cx.theme().muted_foreground),
        )
}

pub fn code_block(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let colors = Palette::active(cx);
    div()
        .id(id)
        .w_full()
        .min_w_0()
        .px(tokens::TAG_INSET)
        .py(tokens::TAG_INSET)
        .rounded(tokens::TAG_RADIUS)
        .bg(rgb(colors.tag))
        .child(
            div()
                .min_w_0()
                .font_family(tokens::TAG_COUNT_FONT_FAMILY)
                .text_size(tokens::TAG_TEXT)
                .line_height(tokens::CHIP_COUNT_LINE)
                .font_weight(tokens::INPUT_WEIGHT)
                .text_color(cx.theme().muted_foreground)
                .child(value.into()),
        )
}

pub fn field_row(
    id: impl Into<crate::ElementId>,
    label: impl Into<SharedString>,
    value: impl crate::IntoElement,
    cx: &App,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .min_w_0()
        .items_start()
        .gap(tokens::COMPACT_INLINE_GAP)
        .child(
            Label::new(label)
                .flex_shrink_0()
                .text_size(tokens::SELECT_TEXT)
                .line_height(tokens::SELECT_LINE)
                .font_weight(tokens::INPUT_WEIGHT)
                .text_color(cx.theme().muted_foreground),
        )
        .child(div().min_w_0().flex_1().child(value))
}
