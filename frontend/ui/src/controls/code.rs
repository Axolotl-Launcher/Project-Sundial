// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Monospace presentation helpers for technical values in Lab panels.

use crate::{
    ActiveTheme, App, Div, ElementId, InteractiveElement, Label, Palette, ParentElement,
    SharedString, Stateful, Styled, div, h_flex, rgb, tokens,
};

/// Renders a compact monospace value as a non-interactive tag that wraps when
/// the surrounding layout constrains its width.
pub fn code_tag(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let colors = Palette::current(cx).colors();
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

/// Renders a full-width monospace block for technical text that may wrap.
pub fn code_block(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let colors = Palette::current(cx).colors();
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

/// Renders a muted field label beside a technical value.
pub fn field_row(label: impl Into<SharedString>, value: impl crate::IntoElement, cx: &App) -> Div {
    h_flex()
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
