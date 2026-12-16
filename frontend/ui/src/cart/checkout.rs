// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The full-screen install review that the selection capsule expands into:
//! a column of selected projects and dependency checks beside the target and
//! the install summary. The caller fills the slots and owns every action.

use gpui_kit::{base::LogicalStyledExt, prelude::FluentBuilder};

use crate::{
    ActiveTheme, App, Button, Div, ElementId, FontWeight, Icon, IconName, InteractiveElement,
    IntoElement, Palette, ParentElement, SharedString, Styled, div, h_flex, px, rgb, tokens,
    v_flex,
};

/// Width of the target and summary column in the reference layout.
pub const CHECKOUT_SIDE_WIDTH: crate::Pixels = px(460.);
/// Narrowest the side column gets before the window is simply too small.
const CHECKOUT_SIDE_MIN_WIDTH: crate::Pixels = px(340.);
/// Widest the two columns grow together before they centre in the window.
pub const CHECKOUT_MAX_WIDTH: crate::Pixels = px(1256.);

const PAGE_X: crate::Pixels = px(48.);
const PAGE_TOP: crate::Pixels = px(38.);
const COLUMN_GAP: crate::Pixels = px(56.);
const TITLE_TEXT: crate::Pixels = px(32.);
const TITLE_LINE: crate::Pixels = px(48.);
const HEADING_TEXT: crate::Pixels = px(19.);
const HEADING_LINE: crate::Pixels = px(29.);
const CARD_RADIUS: crate::Pixels = px(16.);
const CARD_PAD: crate::Pixels = px(24.);
const ROW_MIN_HEIGHT: crate::Pixels = px(78.);
const ROW_X: crate::Pixels = px(18.);
const ROW_ART: crate::Pixels = px(52.);
const ROW_ART_RADIUS: crate::Pixels = px(13.);
const ROW_NAME: crate::Pixels = px(17.);
const ROW_DETAIL: crate::Pixels = px(14.);
const CLOSE_SIZE: crate::Pixels = px(40.);
const CLOSE_RADIUS: crate::Pixels = px(12.);
const TOTAL_TEXT: crate::Pixels = px(24.);
const ACTION_HEIGHT: crate::Pixels = px(48.);
const ACTION_RADIUS: crate::Pixels = px(24.);
const ACTION_START: crate::Pixels = px(30.);
const ACTION_END: crate::Pixels = px(32.);

/// Builds the scrolling page inside the expanded surface.
pub fn checkout_page() -> Div {
    v_flex()
        .w_full()
        .items_center()
        .pt(PAGE_TOP)
        .px(PAGE_X)
        .pb_10()
        .gap_5()
}

/// Builds the bar with "continue choosing" at the start and close at the end.
pub fn checkout_bar() -> Div {
    h_flex()
        .w_full()
        .max_w(CHECKOUT_MAX_WIDTH)
        .justify_between()
        .gap_3()
}

/// Builds the close action; the caller places the Esc hint beside it.
pub fn checkout_close(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let label = label.into();
    crate::secondary_button(id, false, cx)
        .size(CLOSE_SIZE)
        .rounded(CLOSE_RADIUS)
        .ps(px(0.), cx)
        .pe(px(0.), cx)
        .icon(IconName::Close)
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// Builds the page title.
pub fn checkout_title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .max_w(CHECKOUT_MAX_WIDTH)
        .pb_6()
        .text_size(TITLE_TEXT)
        .line_height(TITLE_LINE)
        .font_weight(FontWeight::BOLD)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

/// Builds the two columns: the review on the start side, the summary on the end.
pub fn checkout_columns(main: impl IntoElement, side: impl IntoElement) -> Div {
    h_flex()
        .w_full()
        .max_w(CHECKOUT_MAX_WIDTH)
        .items_start()
        .gap(COLUMN_GAP)
        .child(v_flex().flex_1().min_w_0().gap_8().child(main))
        .child(
            // The side column keeps its reference width on wide windows and
            // shares the space on narrow ones instead of crowding the review.
            v_flex()
                .flex_basis(CHECKOUT_SIDE_WIDTH)
                .flex_shrink(1.)
                .max_w(CHECKOUT_SIDE_WIDTH)
                .min_w(CHECKOUT_SIDE_MIN_WIDTH)
                .gap_5()
                .child(side),
        )
}

/// Builds a section heading with an optional trailing badge.
pub fn checkout_heading(
    text: impl Into<SharedString>,
    badge: Option<impl IntoElement>,
    cx: &App,
) -> Div {
    h_flex()
        .gap_3()
        .child(
            div()
                .text_size(HEADING_TEXT)
                .line_height(HEADING_LINE)
                .font_weight(FontWeight::BOLD)
                .text_color(cx.theme().foreground)
                .child(text.into()),
        )
        .children(badge)
}

/// Builds a card that groups rows or the summary.
pub fn checkout_card(cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    v_flex()
        .w_full()
        .overflow_hidden()
        .rounded(CARD_RADIUS)
        .bg(rgb(colors.surface))
        .border_1()
        .border_color(cx.theme().border)
}

/// Builds a card row: the art, the name and detail, then trailing content.
pub fn checkout_row(
    id: impl Into<ElementId>,
    art: impl IntoElement,
    name: impl IntoElement,
    detail: impl Into<SharedString>,
    cx: &App,
) -> crate::Stateful<Div> {
    let colors = Palette::current(cx).colors();
    h_flex()
        .id(id)
        .w_full()
        .min_h(ROW_MIN_HEIGHT)
        .px(ROW_X)
        .py_3()
        .gap_4()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            h_flex()
                .size(ROW_ART)
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(ROW_ART_RADIUS)
                .bg(rgb(colors.project_cover))
                .child(art),
        )
        .child(
            v_flex().flex_1().min_w_0().gap_1().child(name).child(
                div()
                    .truncate()
                    .text_size(ROW_DETAIL)
                    .text_color(cx.theme().muted_foreground)
                    .child(detail.into()),
            ),
        )
}

/// Builds a row's name line, with room for a status tag after the name.
pub fn checkout_row_name(text: impl Into<SharedString>, cx: &App) -> Div {
    h_flex().min_w_0().gap_2().child(
        div()
            .truncate()
            .text_size(ROW_NAME)
            .font_weight(tokens::SELECT_WEIGHT)
            .text_color(cx.theme().foreground)
            .child(text.into()),
    )
}

/// Builds the muted size or count at a row's end.
pub fn checkout_value(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .text_size(tokens::SELECT_TEXT)
        .font_weight(tokens::INPUT_WEIGHT)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Builds a state glyph: a check when satisfied, a warning when it needs action.
pub fn checkout_state(satisfied: bool, cx: &App) -> Icon {
    let colors = Palette::current(cx).colors();
    if satisfied {
        Icon::new(IconName::CircleCheck).text_color(rgb(colors.teal))
    } else {
        Icon::new(IconName::TriangleAlert).text_color(rgb(colors.amber))
    }
}

/// Builds the padded body of the summary card.
pub fn checkout_summary(cx: &App) -> Div {
    checkout_card(cx).p(CARD_PAD).gap_4()
}

/// Builds one "label · value" line in the summary.
pub fn checkout_summary_line(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    cx: &App,
) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .text_size(tokens::CONTROL_TEXT)
        .text_color(rgb(Palette::current(cx).colors().icon_button_foreground))
        .child(label.into())
        .child(div().text_color(cx.theme().foreground).child(value.into()))
}

/// Builds the file count and total size under the summary's rule.
pub fn checkout_total(
    label: impl Into<SharedString>,
    size: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .w_full()
        .justify_between()
        .items_end()
        .pt_4()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_size(tokens::CONTROL_TEXT)
                .text_color(rgb(colors.icon_button_foreground))
                .child(label.into()),
        )
        .child(
            div()
                .text_size(TOTAL_TEXT)
                .font_weight(FontWeight::BOLD)
                .text_color(cx.theme().foreground)
                .child(size.into()),
        )
}

/// Builds the primary install pill at the end of the summary.
pub fn checkout_action(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    crate::primary_button(id, disabled, cx)
        .h(ACTION_HEIGHT)
        .rounded(ACTION_RADIUS)
        .ps(ACTION_START, cx)
        .pe(ACTION_END, cx)
        .font_weight(FontWeight::BOLD)
}

/// Builds the footnote under the summary, such as when changes take effect.
pub fn checkout_note(text: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .gap_2()
        .px_1()
        .text_size(tokens::SELECT_TEXT)
        .text_color(cx.theme().muted_foreground)
        .child(Icon::new(IconName::Info).size_4())
        .child(text.into())
}

/// Builds the target card's trailing check, shown while the target is valid.
pub fn checkout_target(valid: bool, cx: &App) -> Div {
    div().when(valid, |slot| slot.child(checkout_state(true, cx)))
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/cart/checkout.rs"]
mod tests;
