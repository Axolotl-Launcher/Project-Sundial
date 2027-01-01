// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use gpui_kit::component::button::ButtonCustomVariant;
use gpui_kit::prelude::FluentBuilder;

use crate::{
    ActiveTheme, App, Button, ButtonVariants, Div, ElementId, Icon, IconName, InteractiveElement,
    Palette, ParentElement, SharedString, Sizable, Size, Stateful, Styled, div, h_flex, px, rgb,
    rgba,
    tokens::{self, list},
    v_flex,
};

const CARD_WIDTH: crate::Pixels = px(261.);
const CARD_RADIUS: crate::Pixels = px(20.);
const BODY_TOP: crate::Pixels = px(14.);
const BODY_INSET: crate::Pixels = px(14.);
const BODY_BOTTOM: crate::Pixels = px(12.);
const BODY_GAP: crate::Pixels = px(10.);
const FOOTER_TOP: crate::Pixels = px(10.);
const ART_SIZE: crate::Pixels = px(44.);
const ART_RADIUS: crate::Pixels = px(12.);
const NEW_ICON: crate::Pixels = px(18.);
const NEW_MIN_HEIGHT: crate::Pixels = px(178.);
const LOADER_MARK: crate::Pixels = px(14.);
const LOADER_GAP: crate::Pixels = px(6.);
const COVER_HEIGHT: crate::Pixels = px(172.);
const COVER_INSET: crate::Pixels = px(12.);
const GALLERY_TOP: crate::Pixels = px(12.);
const GALLERY_BOTTOM: crate::Pixels = px(14.);
const GALLERY_GAP: crate::Pixels = px(8.);
const FAVORITE_SIZE: crate::Pixels = crate::BUTTON_HEIGHT;
const FAVORITE_RADIUS: crate::Pixels = crate::tokens::CONTROL_RADIUS;
const FAVORITE_ICON: crate::Pixels = px(15.);
const KIT_ICON_SCALE: f32 = 0.75;

struct CardColors {
    footer: u32,
    badge: u32,
    favorite: u32,
}

const DARK: CardColors = CardColors {
    footer: 0x00000024,
    badge: 0x14121E73,
    favorite: 0x14121E8C,
};

const LIGHT: CardColors = CardColors {
    footer: 0x00000006,
    badge: 0xFFFFFF8C,
    favorite: 0xFFFFFFBF,
};

fn card_colors(palette: Palette) -> &'static CardColors {
    match palette {
        Palette::Dark => &DARK,
        Palette::Light => &LIGHT,
    }
}

pub fn instance_card(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let palette = Palette::current(cx);
    let rows = palette.list_colors();
    let colors = palette.colors();
    let (fill, border) = if selected {
        (rows.selected, cx.theme().primary.opacity(0.45))
    } else {
        (colors.card, cx.theme().border)
    };
    v_flex()
        .id(id)
        .w(CARD_WIDTH)
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(CARD_RADIUS)
        .border_1()
        .border_color(border)
        .bg(rgb(fill))
        .when(palette == Palette::Dark, |tile| {
            let tile = crate::library::tile_surface(tile, CARD_RADIUS, cx);
            if selected {
                tile.bg(rgb(fill)).border_color(cx.theme().ring)
            } else {
                tile.border_color(cx.theme().transparent)
            }
        })
}

pub fn card_body() -> Div {
    v_flex()
        .w_full()
        .gap(BODY_GAP)
        .pt(BODY_TOP)
        .px(BODY_INSET)
        .pb(BODY_BOTTOM)
}

pub fn card_art(cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .size(ART_SIZE)
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(ART_RADIUS)
        .bg(rgb(colors.menu_picker_well))
}

pub fn card_footer(cx: &App) -> Div {
    let palette = Palette::current(cx);
    h_flex()
        .w_full()
        .justify_end()
        .gap(BODY_GAP)
        .pt(FOOTER_TOP)
        .px(BODY_INSET)
        .pb(BODY_BOTTOM)
        .border_t_1()
        .border_color(cx.theme().border)
        .bg(rgba(card_colors(palette).footer))
}

pub fn gallery_cover(cx: &App) -> Div {
    div()
        .relative()
        .w_full()
        .h(COVER_HEIGHT)
        .flex_shrink_0()
        .overflow_hidden()
        .bg(rgb(Palette::current(cx).colors().menu_picker_well))
}

pub fn gallery_badge(cx: &App) -> Div {
    h_flex()
        .absolute()
        .left(COVER_INSET)
        .bottom(COVER_INSET)
        .size(ART_SIZE)
        .items_center()
        .justify_center()
        .rounded(ART_RADIUS)
        .bg(rgba(card_colors(Palette::current(cx)).badge))
}

pub fn gallery_favorite(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let fill: crate::Hsla = rgba(card_colors(Palette::current(cx)).favorite).into();
    let style = ButtonCustomVariant::new(cx)
        .color(fill)
        .foreground(cx.theme().foreground)
        .hover(cx.theme().secondary_hover)
        .active(cx.theme().secondary_active);
    let label = label.into();
    Button::new(id)
        .custom(style)
        .absolute()
        .top(COVER_INSET)
        .right(COVER_INSET)
        .with_size(Size::Size(FAVORITE_ICON * KIT_ICON_SCALE.recip()))
        .size(FAVORITE_SIZE)
        .rounded(FAVORITE_RADIUS)
        .icon(IconName::Star)
        .accessibility_label(label.clone())
        .tooltip(label)
}

pub fn gallery_body() -> Div {
    v_flex()
        .w_full()
        .gap(GALLERY_GAP)
        .pt(GALLERY_TOP)
        .px(BODY_INSET)
        .pb(GALLERY_BOTTOM)
}

pub fn card_loader(kind: &str, name: impl Into<SharedString>, cx: &App) -> Div {
    let mark =
        crate::LoaderMark::for_kind(kind).map(|mark| crate::loader_mark(mark, LOADER_MARK, cx));
    h_flex()
        .flex_shrink_0()
        .gap(LOADER_GAP)
        .children(mark)
        .child(
            div()
                .text_size(list::META_TEXT)
                .line_height(list::META_LINE)
                .font_weight(tokens::INPUT_WEIGHT)
                .text_color(rgb(Palette::current(cx).colors().icon_button_foreground))
                .child(name.into()),
        )
}

pub fn new_instance_card(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let colors = Palette::current(cx).colors();
    let tone = rgb(colors.icon_button_foreground);
    let well = h_flex()
        .size(ART_SIZE)
        .items_center()
        .justify_center()
        .rounded(ART_RADIUS)
        .bg(cx.theme().secondary)
        .child(Icon::new(IconName::Plus).size(NEW_ICON).text_color(tone));
    v_flex()
        .id(id)
        .w(CARD_WIDTH)
        .min_h(NEW_MIN_HEIGHT)
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap(BODY_GAP)
        .rounded(CARD_RADIUS)
        .bg(rgb(Palette::current(cx).list_colors().even))
        .when(cx.theme().is_dark(), |tile| {
            crate::library::tile_surface(tile, CARD_RADIUS, cx)
        })
        .cursor_pointer()
        .child(well)
        .child(
            div()
                .text_size(list::VALUE_TEXT)
                .line_height(list::VALUE_LINE)
                .font_weight(tokens::SELECT_WEIGHT)
                .text_color(tone)
                .child(label.into()),
        )
}

#[cfg(test)]
#[path = "../../../tests/frontend/ui/src/card.rs"]
mod tests;
