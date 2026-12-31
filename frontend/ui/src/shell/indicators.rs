// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::NavigationFrame;
use gpui_kit::{
    base::{LogicalStyledExt, TestSupportExt as _, Transition, transition},
    component::{Selectable, button::ButtonCustomVariant},
    prelude::FluentBuilder,
};

use crate::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, Div, ElementId, Hsla, Icon,
    InteractiveElement, Label, Palette, ParentElement, Placement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, SurfaceLevels, Window, div, h_flex, motion, rgb, rgba,
    tokens, tonal_button, v_flex,
};

#[derive(Clone, Copy)]
pub enum TagKind {
    Primary,
    Neutral,
    Source,
    Snapshot,
    AprilFools,
    Count,
}

pub fn tag(
    id: impl Into<ElementId>,
    kind: TagKind,
    label: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let colors = Palette::current(cx).colors();
    let muted = cx.theme().muted_foreground;
    let (fill, text): (Hsla, Hsla) = match kind {
        TagKind::Primary => (
            rgb(colors.accent_soft).into(),
            rgb(colors.accent_text).into(),
        ),
        TagKind::Neutral | TagKind::Source => (rgb(colors.tag).into(), muted),
        TagKind::Count => (
            cx.theme().secondary,
            rgb(colors.icon_button_foreground).into(),
        ),
        TagKind::Snapshot => (rgba(colors.amber_fill).into(), rgb(colors.amber).into()),
        TagKind::AprilFools => (rgba(colors.teal_fill).into(), rgb(colors.teal).into()),
    };
    let weight = match kind {
        TagKind::Snapshot | TagKind::AprilFools => tokens::SELECT_WEIGHT,
        _ => tokens::INPUT_WEIGHT,
    };
    let source = matches!(kind, TagKind::Source);
    h_flex()
        .id(id)
        .items_center()
        .justify_center()
        .h(tokens::TAG_HEIGHT)
        .min_w(tokens::TAG_HEIGHT)
        .px(tokens::TAG_INSET)
        .rounded(tokens::TAG_RADIUS)
        .bg(fill)
        .when(source, |tag| {
            tag.min_w(tokens::TAG_SOURCE_WIDTH)
                .px_0()
                .pb(tokens::TAG_SOURCE_BOTTOM_INSET)
        })
        .child(
            Label::new(label)
                .min_w_0()
                .truncate()
                .text_size(tokens::TAG_TEXT)
                .line_height(if source {
                    tokens::CHIP_COUNT_LINE
                } else {
                    tokens::TAG_HEIGHT
                })
                .text_color(text)
                .font_weight(weight)
                .when(matches!(kind, TagKind::Count), |label| {
                    label.font_family(tokens::TAG_COUNT_FONT_FAMILY)
                }),
        )
}

pub fn category_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    count: u32,
    selected: bool,
    warning: bool,
    cx: &App,
) -> Button {
    let colors = Palette::current(cx).colors();
    let label = label.into();
    let (button, label_color, count_color, weight) = if selected {
        let accent = rgb(colors.accent_text).into();
        (
            tonal_button(id, false, cx),
            accent,
            accent,
            tokens::SELECT_WEIGHT,
        )
    } else {
        let count_color = if warning {
            rgb(colors.amber).into()
        } else {
            cx.theme().muted_foreground
        };
        (
            unselected_chip(id, cx),
            rgb(colors.icon_button_foreground).into(),
            count_color,
            tokens::INPUT_WEIGHT,
        )
    };
    button
        .h(tokens::SMALL_BUTTON_HEIGHT)
        .rounded(tokens::SMALL_BUTTON_RADIUS)
        .px(tokens::SELECT_START)
        .selected(selected)
        .toggled(selected)
        .accessibility_label(crate::SharedString::from(format!("{label}, {count}")))
        .child(
            h_flex()
                .flex_row_dir(cx)
                .items_center()
                .min_w_0()
                .gap(tokens::COMPACT_INLINE_GAP)
                .child(
                    div()
                        .min_w_0()
                        .text_ellipsis()
                        .text_size(tokens::SELECT_TEXT)
                        .line_height(tokens::SELECT_LINE)
                        .font_weight(weight)
                        .text_color(label_color)
                        .child(label),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(tokens::TAG_TEXT)
                        .line_height(tokens::CHIP_COUNT_LINE)
                        .font_weight(tokens::SELECT_WEIGHT)
                        .text_color(count_color)
                        .child(count.to_string()),
                ),
        )
}

fn unselected_chip(id: impl Into<ElementId>, cx: &App) -> Button {
    let colors = Palette::current(cx).colors();
    let hover = rgba(colors.icon_button_hover).into();
    let active = rgba(colors.icon_button_active).into();
    let style = ButtonCustomVariant::new(cx)
        .foreground(rgb(colors.icon_button_foreground).into())
        .hover(hover)
        .active(active);
    Button::new(id).custom(style)
}

pub fn navigation_tile(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &App,
) -> Button {
    let colors = Palette::current(cx).colors();
    let color = if selected {
        colors.accent_text
    } else {
        colors.icon_button_foreground
    };
    let glyph = icon
        .into()
        .size(tokens::NAV_ICON_SIZE)
        .text_color(rgb(color));
    navigation_tile_with_art(id, glyph, label, selected, cx)
}

pub fn navigation_tile_with_art(
    id: impl Into<ElementId>,
    icon: impl crate::IntoElement,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &App,
) -> Button {
    let label = label.into();
    let colors = Palette::current(cx).colors();
    let selected_bg = rgb(colors.nav_selected).into();
    let foreground = if selected {
        cx.theme().sidebar_accent_foreground
    } else {
        cx.theme().sidebar_foreground
    };
    let style = ButtonCustomVariant::new(cx)
        .foreground(foreground)
        .hover(rgba(colors.icon_button_hover).into())
        .active(selected_bg);
    tile_button(id, label.clone(), selected, style)
        .selected(selected)
        .child(navigation_tile_content(icon, label, selected, 1.))
}

fn tile_button(
    id: impl Into<ElementId>,
    label: SharedString,
    selected: bool,
    style: ButtonCustomVariant,
) -> Button {
    Button::new(id)
        .custom(style)
        .toggled(selected)
        .w(tokens::NAV_WIDTH)
        .h(tokens::NAV_HEIGHT)
        .py_0()
        .px_0()
        .rounded(tokens::NAV_RADIUS)
        .accessibility_label(label.clone())
        .tooltip(label)
}

impl NavigationFrame {
    pub fn departing_tile(
        self,
        icon: Icon,
        caption: &'static str,
        selected: bool,
        cx: &App,
    ) -> Div {
        let theme = cx.theme();
        let glyph = icon.size(tokens::NAV_ICON_SIZE);
        navigation_tile_content(glyph, caption.into(), selected, self.labels)
            .w(self.tile_width())
            .h(self.tile_height())
            .rounded(tokens::NAV_RADIUS)
            .text_color(theme.sidebar_foreground)
            .when(selected, |tile| {
                tile.bg(theme.sidebar_accent)
                    .text_color(theme.sidebar_accent_foreground)
            })
    }

    pub fn sidebar_tile(
        self,
        id: &'static str,
        icon: Icon,
        [label, caption]: [&'static str; 2],
        selected: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Button {
        let hovered = window.use_keyed_state((ElementId::from(id), "rail-hover"), cx, |_, _| false);
        let fade = Transition::new(motion::EXIT_DURATION).easing(motion::DECELERATE_MID);
        let hover = transition(
            (id, "rail-tint"),
            f32::from(*hovered.read(cx)),
            fade,
            window,
            cx,
        );
        let amount = transition(
            (id, "rail-selection"),
            f32::from(selected),
            Transition::new(motion::SWAP_DURATION).easing(motion::DECELERATE_MIN),
            window,
            cx,
        );
        let theme = cx.theme();
        let tint = Hsla::from(rgba(Palette::current(cx).colors().icon_button_hover)).opacity(hover);
        let selection = theme.sidebar_accent.opacity(amount);
        let fill = if selection.a > 0. {
            let alpha = tint.a + selection.a * (1. - tint.a);
            selection.blend(tint.alpha(tint.a / alpha)).alpha(alpha)
        } else {
            tint
        };
        let foreground = theme
            .sidebar_foreground
            .blend(theme.sidebar_accent_foreground.opacity(amount));
        let style = ButtonCustomVariant::new(cx)
            .foreground(foreground)
            .hover(fill)
            .active(theme.secondary_active);
        let glyph = icon.size(tokens::NAV_ICON_SIZE).text_color(foreground);
        tile_button(id, label.into(), selected, style)
            .w(self.tile_width())
            .h(self.tile_height())
            .bg(fill)
            .on_hover(move |over, _, cx| hovered.write(cx, *over))
            .when(
                self.target == super::NavigationLayout::CompactSidebar,
                |button| {
                    button
                        .tooltip_show_delay(std::time::Duration::ZERO)
                        .tooltip_placement(Placement::Right)
                },
            )
            .child(navigation_tile_content(
                glyph,
                caption.into(),
                selected,
                self.labels,
            ))
    }
}

fn navigation_tile_content(
    icon: impl crate::IntoElement,
    label: SharedString,
    selected: bool,
    visibility: f32,
) -> Div {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(tokens::NAV_GAP * visibility)
        .child(icon)
        .when(visibility > 0., |tile| {
            tile.child(
                div()
                    .h(tokens::SELECT_LINE * visibility)
                    .opacity(visibility)
                    .w_full()
                    .whitespace_nowrap()
                    .text_center()
                    .text_size(if label.is_ascii() {
                        tokens::NAV_CAPTION_SMALL
                    } else {
                        tokens::SELECT_TEXT
                    })
                    .line_height(tokens::SELECT_LINE)
                    .font_weight(if selected {
                        crate::FontWeight::BOLD
                    } else {
                        tokens::INPUT_WEIGHT
                    })
                    .child(label),
            )
        })
}

pub fn navigation_rail(
    id: impl Into<ElementId>,
    frame: NavigationFrame,
    primary: impl IntoIterator<Item = AnyElement>,
    footer: impl IntoIterator<Item = AnyElement>,
) -> AnyElement {
    use crate::IntoElement as _;

    let group = || {
        v_flex()
            .w(frame.tile_width())
            .relative()
            .left(frame.sidebar_width() - frame.tile_width() - tokens::SIDEBAR_INSET_X)
            .gap(tokens::SIDEBAR_GROUP_GAP)
    };
    v_flex()
        .id(id)
        .test_support()
        .h_full()
        .w(frame.sidebar_width())
        .opacity(1. - frame.top)
        .flex_shrink_0()
        .min_w_0()
        .overflow_x_hidden()
        .pt(tokens::SIDEBAR_TOP)
        .pb(tokens::SIDEBAR_BOTTOM)
        .overflow_y_scroll()
        .child(group().children(primary))
        .child(div().flex_1().min_h(tokens::SIDEBAR_SPACER_MIN))
        .child(group().children(footer))
        .into_any_element()
}

pub fn edge_tabs(cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    v_flex()
        .items_center()
        .gap_1()
        .p_1p5()
        .rounded_l(tokens::EDGE_TABS_RADIUS)
        .bg(surfaces.raised)
        .border_1()
        .border_color(surfaces.border)
}
