// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared banner designer widgets: previews, headings and dye swatch grids.

use super::icons::item_icon;
use super::images::BannerImages;
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BANNER_FACE_HEIGHT, BANNER_FACE_WIDTH, BannerDesign, DyeColor,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, ClickEvent, DesignIcon, Div, Entity, FontWeight, Icon,
    IntoElement, SurfaceLevels, Window, div, img, px, rgb, v_flex,
};
use std::rc::Rc;

pub(super) fn section(label: &'static str, cx: &App) -> Div {
    v_flex().gap_2().child(
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .child(tr(cx, label)),
    )
}

pub(super) fn banner_preview(
    images: &BannerImages,
    design: &BannerDesign,
    scale: u32,
    _cx: &App,
) -> AnyElement {
    let scale = scale.max(1);
    let image = images.image(design, scale);
    let width = BANNER_FACE_WIDTH as f32 * scale as f32;
    let height = BANNER_FACE_HEIGHT as f32 * scale as f32;
    img(image)
        .w(px(width))
        .h(px(height))
        .flex_shrink_0()
        .rounded(px(2.))
        .into_any_element()
}

pub(super) fn framed_preview(
    images: &BannerImages,
    design: &BannerDesign,
    scale: u32,
    cx: &App,
) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    div()
        .flex_shrink_0()
        .rounded(px(2.))
        .border_1()
        .border_color(surfaces.border)
        .overflow_hidden()
        .child(banner_preview(images, design, scale, cx))
}

pub(super) fn color_swatch(color: DyeColor, size: f32, cx: &App) -> Div {
    let [red, green, blue] = color.rgb();
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(size))
        .rounded(px(4.))
        .border_1()
        .border_color(cx.theme().foreground.opacity(0.2))
        .bg(rgb(u32::from_be_bytes([0, red, green, blue])))
}

/// Black or white tick chosen by WCAG relative luminance so it stays readable.
fn tick_color(color: DyeColor) -> u32 {
    let linear = |channel: u8| {
        let value = f64::from(channel) / 255.;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let [red, green, blue] = color.rgb();
    let luminance = 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
    if luminance > 0.25 { 0x000000 } else { 0xffffff }
}

/// The sixteen vanilla dye swatches in game index order, eight per row.
pub(super) fn color_grid(
    id_prefix: &'static str,
    selected: DyeColor,
    items: &Entity<crate::banner_designer::icons::ItemIcons>,
    banner_items: bool,
    on_select: impl Fn(DyeColor, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let surfaces = SurfaceLevels::current(cx);
    let on_select = Rc::new(on_select);
    let mut grid = div().grid().grid_cols(8).gap_2().w_full();
    for color in DyeColor::ALL {
        let pick = Rc::clone(&on_select);
        let active = color == selected;
        let item_id = if banner_items {
            color.banner_item()
        } else {
            color.dye_item()
        };
        grid = grid.child(
            div()
                .id((id_prefix, color as usize))
                .h(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(if active {
                    cx.theme().primary
                } else {
                    surfaces.border
                })
                .bg(if active {
                    surfaces.accent_soft
                } else {
                    surfaces.raised
                })
                .cursor_pointer()
                .hover(|style| style.bg(surfaces.overlay))
                .aria_label(tr(cx, super::names::color_key(color)))
                .on_click(move |_: &ClickEvent, window, cx| pick(color, window, cx))
                .child(
                    color_swatch(color, 20., cx).child(
                        Icon::new(DesignIcon::Check)
                            .size(px(12.))
                            .text_color(rgb(tick_color(color)))
                            .when(!active, |icon| icon.opacity(0.)),
                    ),
                )
                .child(item_icon(items, &item_id, 16., cx)),
        );
    }
    grid.into_any_element()
}
