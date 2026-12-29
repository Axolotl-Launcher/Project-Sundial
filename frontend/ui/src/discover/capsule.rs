// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Discover's floating selection capsule at the bottom of the window and the
//! pending list it unfolds. Scrolling content reserves room for it.

use gpui_kit::{base::LogicalStyledExt, prelude::FluentBuilder};

use crate::discover_overlay::float_elevation;
use crate::{
    ActiveTheme, App, Button, ButtonVariants, Div, ElementId, FontWeight, Icon, Palette,
    SharedString, Styled, div, h_flex, px, rgb, v_flex,
};

/// Height of the selection capsule; scrolling content reserves this much plus [`CAPSULE_BOTTOM`].
pub const CAPSULE_HEIGHT: crate::Pixels = px(64.);
/// Gap between the capsule and the window's bottom edge.
pub const CAPSULE_BOTTOM: crate::Pixels = px(28.);

/// Inset fractions of the collapsed capsule within the page it expands over.
const CAPSULE_SIDE: f32 = 0.3;
const CAPSULE_TOP: f32 = 0.88;

/// Grows a page-filling surface out of the selection capsule.
pub fn expand_from_capsule<E: Styled>(element: E, progress: f32, cx: &App) -> E {
    let rest = 1. - progress;
    let capsule = rgb(Palette::current(cx).colors().floating_toolbar);
    element
        .top(crate::relative(CAPSULE_TOP * rest))
        .left(crate::relative(CAPSULE_SIDE * rest))
        .right(crate::relative(CAPSULE_SIDE * rest))
        .bottom(CAPSULE_BOTTOM * rest)
        .rounded(CAPSULE_HEIGHT / 2. * rest)
        .bg(cx
            .theme()
            .background
            .blend(crate::Hsla::from(capsule).opacity(rest)))
}

const CAPSULE_RADIUS: crate::Pixels = px(32.);
const CAPSULE_START: crate::Pixels = px(22.);
const CAPSULE_END: crate::Pixels = px(8.);
const CAPSULE_ICON: crate::Pixels = px(22.);
const CAPSULE_ART: crate::Pixels = px(34.);
const CAPSULE_ART_RADIUS: crate::Pixels = px(10.);
const CAPSULE_ART_OVERLAP: crate::Pixels = px(-10.);
const CAPSULE_RULE: crate::Pixels = px(22.);
const NEXT_HEIGHT: crate::Pixels = px(48.);
const NEXT_RADIUS: crate::Pixels = px(24.);
const NEXT_TEXT: crate::Pixels = px(17.);
const COUNT_HEIGHT: crate::Pixels = px(40.);
const COUNT_TEXT: crate::Pixels = px(16.);
const COUNT_RADIUS: crate::Pixels = px(12.);
const COUNT_START: crate::Pixels = px(4.);
const COUNT_END: crate::Pixels = px(10.);
const NEXT_START: crate::Pixels = px(28.);
const NEXT_END: crate::Pixels = px(24.);
const LIST_WIDTH: crate::Pixels = px(420.);
const LIST_MAX_HEIGHT: crate::Pixels = px(420.);
const LIST_RADIUS: crate::Pixels = px(18.);

/// Builds the floating capsule; the caller centres it and adds the controls.
pub fn selection_capsule(cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .h(CAPSULE_HEIGHT)
        .gap_3()
        .ps(CAPSULE_START - px(1.), cx)
        .pe(CAPSULE_END - px(1.), cx)
        .rounded(CAPSULE_RADIUS)
        .bg(rgb(colors.floating_toolbar))
        .border_1()
        .border_color(cx.theme().border)
        .shadow(float_elevation(cx))
}

/// Builds the capsule's list glyph and count, the trigger for the pending list.
pub fn capsule_count(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Button {
    let colors = Palette::current(cx).colors();
    Button::new(id)
        .ghost()
        .h(COUNT_HEIGHT)
        .rounded(COUNT_RADIUS)
        .ps(COUNT_START, cx)
        .pe(COUNT_END, cx)
        .text_size(COUNT_TEXT)
        .font_weight(FontWeight::BOLD)
        .icon_size(CAPSULE_ICON)
        .icon(Icon::new(crate::DesignIcon::ListChecks).text_color(rgb(colors.accent_text)))
        .label(label)
}

/// Builds the divider between the count and the project icons.
pub fn capsule_rule(cx: &App) -> Div {
    div()
        .w_px()
        .h(CAPSULE_RULE)
        .flex_shrink_0()
        .bg(cx.theme().border)
}

/// Builds one stacked project icon; later icons overlap earlier ones.
pub fn capsule_art(first: bool, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .size(CAPSULE_ART)
        .flex_shrink_0()
        .when(!first, |art| art.ml(CAPSULE_ART_OVERLAP))
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(CAPSULE_ART_RADIUS)
        .border_2()
        .border_color(rgb(colors.floating_toolbar))
        .bg(rgb(colors.project_cover))
}

/// Builds the capsule's next step, which expands into the review.
pub fn capsule_next(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    crate::primary_button(id, disabled, cx)
        .h(NEXT_HEIGHT)
        .rounded(NEXT_RADIUS)
        .ps(NEXT_START, cx)
        .pe(NEXT_END, cx)
        .text_size(NEXT_TEXT)
        .font_weight(FontWeight::BOLD)
}

/// Builds the pending list that unfolds above the capsule.
pub fn selection_sheet(cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    v_flex()
        .w(LIST_WIDTH)
        .max_h(LIST_MAX_HEIGHT)
        .overflow_hidden()
        .rounded(LIST_RADIUS)
        .bg(rgb(colors.preview_surface))
        .border_1()
        .border_color(cx.theme().border)
        .shadow(float_elevation(cx))
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/discover/capsule.rs"]
mod tests;
