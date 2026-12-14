// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Discover's floating preview drawer over the results. It floats above
//! content that keeps its own layout and scroll position.

use gpui_kit::{base::LogicalStyledExt, prelude::FluentBuilder};

use crate::{
    ActiveTheme, App, BoxShadow, Button, ButtonVariants, Div, ElementId, FontWeight, Icon,
    IntoElement, Palette, ParentElement, SharedString, Styled, div, h_flex, px, rgb, rgba, tokens,
    v_flex,
};

/// Width of the preview drawer in the reference layout.
pub const DRAWER_WIDTH: crate::Pixels = px(478.);
/// Gap between the drawer and the window edges.
pub const DRAWER_INSET: crate::Pixels = px(18.);

const DRAWER_RADIUS: crate::Pixels = px(21.);
const DRAWER_HEADER: crate::Pixels = px(54.);
const DRAWER_X: crate::Pixels = px(18.);
const HEADER_BUTTON: crate::Pixels = px(34.);
const HEADER_ICON: crate::Pixels = px(18.);
const HEADER_RADIUS: crate::Pixels = px(10.);
const HEADER_RULE: crate::Pixels = px(18.);
const COVER_HEIGHT: crate::Pixels = px(234.);
const COVER_RADIUS: crate::Pixels = px(14.);
const ICON_SIZE: crate::Pixels = px(72.);
const ICON_RADIUS: crate::Pixels = px(18.);
const ICON_RING: crate::Pixels = px(4.);
const ICON_OVERLAP: crate::Pixels = px(39.);
const NAME_TEXT: crate::Pixels = px(25.);
const NAME_LINE: crate::Pixels = px(36.);
const SUMMARY_TEXT: crate::Pixels = px(15.);
const SUMMARY_LINE: crate::Pixels = px(25.);
const SECTION_TEXT: crate::Pixels = px(16.);
const SECTION_LINE: crate::Pixels = px(24.);
const FILE_RADIUS: crate::Pixels = px(13.);
const FILE_ART: crate::Pixels = px(43.);
const FILE_ART_RADIUS: crate::Pixels = px(11.);
const FILE_ICON: crate::Pixels = px(21.);
const FILE_NAME: crate::Pixels = px(15.);
const FOOTER_Y: crate::Pixels = px(12.);
const FOOTER_X: crate::Pixels = px(15.);
const FOOTER_ACTION: crate::Pixels = px(44.);
const HEADER_X: crate::Pixels = px(12.);
const FOOTER_ACTION_START: crate::Pixels = px(26.);
const FOOTER_ACTION_END: crate::Pixels = px(28.);

/// Shadow colors for the floating surfaces, darker than menus because they
/// cover a larger area of busy art.
struct FloatColors {
    far: u32,
    near: u32,
}

const DARK: FloatColors = FloatColors {
    far: 0x080B185E,
    near: 0x080B1859,
};

const LIGHT: FloatColors = FloatColors {
    far: 0x1E233233,
    near: 0x1E23321F,
};

pub(crate) fn float_elevation(cx: &App) -> Vec<BoxShadow> {
    let palette = Palette::current(cx);
    let tones = match palette {
        Palette::Dark => &DARK,
        Palette::Light => &LIGHT,
    };
    // CSS/Figma blur radii are 2x GPUI's Gaussian sigma.
    let mut shadows = vec![
        tokens::shadow_offset(tones.far, px(10.), px(20.), false),
        tokens::shadow_offset(tones.near, px(4.), px(6.), false),
    ];
    shadows.extend(palette.colors().highlight_elevation());
    shadows
}

/// Builds the floating drawer; the caller positions it and adds the sections.
pub fn preview_drawer(cx: &App) -> Div {
    v_flex()
        .absolute()
        .top(DRAWER_INSET)
        .bottom(DRAWER_INSET)
        .right(DRAWER_INSET)
        .w(DRAWER_WIDTH)
        .max_w_full()
        .overflow_hidden()
        .rounded(DRAWER_RADIUS)
        .bg(rgb(Palette::current(cx).colors().menu_bg))
        .shadow(float_elevation(cx))
}

/// Builds the drawer's header row for close, expand, the title and paging.
pub fn drawer_header() -> Div {
    h_flex()
        .w_full()
        .h(DRAWER_HEADER)
        .flex_shrink_0()
        .gap_1()
        .px(HEADER_X)
}

/// Builds a quiet header action such as close, expand or the next project.
pub fn drawer_icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let label = label.into();
    let colors = Palette::current(cx).colors();
    Button::new(id)
        .ghost()
        .size(HEADER_BUTTON)
        .rounded(HEADER_RADIUS)
        .icon_size(HEADER_ICON)
        .icon(icon.into().text_color(rgb(colors.icon_button_foreground)))
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// Builds the short divider between the header actions and the title.
pub fn drawer_header_rule(cx: &App) -> Div {
    div()
        .w(px(1.))
        .h(HEADER_RULE)
        .mx_2()
        .bg(rgba(Palette::current(cx).colors().menu_separator))
}

/// Builds the scrolling column under the header.
pub fn drawer_body() -> Div {
    v_flex().w_full().px(DRAWER_X).pb_6().gap_4()
}

/// Builds the drawer's cover well; the caller adds the image.
pub fn drawer_cover(cx: &App) -> Div {
    div()
        .relative()
        .w_full()
        .h(COVER_HEIGHT)
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(COVER_RADIUS)
        .bg(rgb(Palette::current(cx).colors().menu_picker_well))
}

/// Builds the project icon that overlaps the drawer cover's lower edge.
pub fn drawer_icon(cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .size(ICON_SIZE)
        .flex_shrink_0()
        .mt(-ICON_OVERLAP)
        .ml_3()
        .p(ICON_RING)
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(ICON_RADIUS)
        .bg(rgb(colors.menu_bg))
        .shadow(colors.secondary_elevation())
}

/// Builds the drawer's project name.
pub fn drawer_name(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .text_size(NAME_TEXT)
        .line_height(NAME_LINE)
        .font_weight(FontWeight::EXTRA_BOLD)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

/// Builds the drawer's summary paragraph.
pub fn drawer_summary(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .text_size(SUMMARY_TEXT)
        .line_height(SUMMARY_LINE)
        .text_color(rgb(Palette::current(cx).colors().icon_button_foreground))
        .child(text.into())
}

/// Builds a hairline between drawer sections.
pub fn drawer_rule(cx: &App) -> Div {
    div()
        .w_full()
        .h(px(1.))
        .flex_shrink_0()
        .bg(rgba(Palette::current(cx).colors().menu_separator))
}

/// Builds a section heading with an optional trailing note.
pub fn drawer_section(title: impl Into<SharedString>, note: Option<SharedString>, cx: &App) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_size(SECTION_TEXT)
                .line_height(SECTION_LINE)
                .font_weight(FontWeight::BOLD)
                .text_color(cx.theme().foreground)
                .child(title.into()),
        )
        .when_some(note, |row, note| {
            row.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(tokens::CONTROL_TEXT)
                    .font_weight(tokens::INPUT_WEIGHT)
                    .text_color(cx.theme().muted_foreground)
                    .child(note),
            )
        })
}

/// Builds the release card: a file glyph, the version name and its facts.
pub fn drawer_release(
    name: impl Into<SharedString>,
    badge: Option<impl IntoElement>,
    facts: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .w_full()
        .gap_3()
        .p_3()
        .rounded(FILE_RADIUS)
        .bg(colors.recessed())
        .shadow(colors.recessed_elevation())
        .child(
            h_flex()
                .size(FILE_ART)
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(FILE_ART_RADIUS)
                .bg(rgb(colors.toolbar))
                .child(
                    Icon::new(crate::DesignIcon::FileBox)
                        .size(FILE_ICON)
                        .text_color(rgb(colors.icon_button_foreground)),
                ),
        )
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .gap_0p5()
                .child(
                    h_flex()
                        .min_w_0()
                        .gap_2()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(FILE_NAME)
                                .font_weight(tokens::SELECT_WEIGHT)
                                .text_color(cx.theme().foreground)
                                .child(name.into()),
                        )
                        .children(badge),
                )
                .child(
                    div()
                        .text_size(tokens::SELECT_TEXT)
                        .font_weight(tokens::INPUT_WEIGHT)
                        .text_color(cx.theme().muted_foreground)
                        .child(facts.into()),
                ),
        )
}

/// Builds the footer band for the target and the primary action.
pub fn drawer_footer(cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .w_full()
        .flex_shrink_0()
        .gap_3()
        .py(FOOTER_Y)
        .px(FOOTER_X)
        .bg(rgb(colors.toolbar))
        .border_t_1()
        .border_color(rgba(colors.menu_separator))
}

/// Builds the footer's primary action pill.
pub fn drawer_action(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    crate::primary_button(id, disabled, cx)
        .flex_shrink_0()
        .h(FOOTER_ACTION)
        .rounded(FOOTER_ACTION / 2.)
        .ps(FOOTER_ACTION_START, cx)
        .pe(FOOTER_ACTION_END, cx)
        .text_size(SECTION_TEXT)
        .font_weight(FontWeight::BOLD)
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/discover/overlay.rs"]
mod tests;
