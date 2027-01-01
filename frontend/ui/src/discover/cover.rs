// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use crate::{
    ActiveTheme, AnyElement, App, Bounds, Corners, Div, FontWeight, Icon, Img, IntoElement,
    ObjectFit, Palette, ParentElement, Pixels, RenderImage, Styled, StyledImage, canvas, div,
    h_flex, hsla, point, px, rgb, size,
};
use gpui_kit::{component::Colorize, prelude::FluentBuilder};

pub(super) const COVER_HEIGHT: Pixels = px(160.);
const COMPACT_COVER_HEIGHT: Pixels = px(124.);
pub(super) const COVER_RADIUS: Pixels = px(15.);
pub(super) const COVER_BOTTOM_RADIUS: Pixels = px(8.);
pub(super) const FALLBACK_ICON: Pixels = px(72.);
const FALLBACK_RADIUS: Pixels = px(20.);

pub fn project_cover_height(compact: bool) -> Pixels {
    if compact {
        COMPACT_COVER_HEIGHT
    } else {
        COVER_HEIGHT
    }
}

fn backdrop_layer((image, region): (Arc<RenderImage>, Bounds<f32>)) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let width = bounds.size.width;
            let height = bounds.size.height;
            let padded = Bounds::new(
                bounds.origin + point(width * region.origin.x, height * region.origin.y),
                size(width * region.size.width, height * region.size.height),
            );
            let corners = Corners {
                top_left: COVER_RADIUS,
                top_right: COVER_RADIUS,
                bottom_left: COVER_BOTTOM_RADIUS,
                bottom_right: COVER_BOTTOM_RADIUS,
            };
            if window
                .paint_image(bounds, padded, corners, image, 0, false)
                .is_err()
            {
                tracing::warn!("Could not paint project cover backdrop");
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

fn cover_fill(cx: &App) -> crate::Hsla {
    rgb(Palette::current(cx).colors().project_cover).into()
}

fn project_cover_frame(image: Option<Img>) -> Div {
    cover(image, COVER_HEIGHT, COVER_RADIUS, COVER_BOTTOM_RADIUS)
}

pub fn project_cover(image: Option<Img>, cx: &App) -> Div {
    let placeholder = image.is_none();
    project_cover_frame(image).when(placeholder, |frame| frame.bg(cover_fill(cx)))
}

pub fn instance_cover(image: Option<Img>, cx: &App) -> Div {
    cover(image, px(158.), px(14.), Pixels::ZERO).bg(cover_fill(cx))
}

fn cover(image: Option<Img>, height: Pixels, top: Pixels, bottom: Pixels) -> Div {
    div()
        .relative()
        .w_full()
        .h(height)
        .flex_shrink_0()
        .overflow_hidden()
        .rounded_t(top)
        .rounded_b(bottom)
        .children(image.map(|image| {
            image
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded_t(top)
                .rounded_b(bottom)
        }))
}

pub(super) fn name_color(name: &str) -> crate::Hsla {
    let hue = name
        .bytes()
        .fold(0_u16, |hash, byte| (hash * 31 + u16::from(byte)) % 360);
    hsla(f32::from(hue) / 360., 0.36, 0.45, 1.)
}

pub fn result_icon(name: &str, icon: Option<Img>, size: Pixels, radius: Pixels, cx: &App) -> Div {
    let well = h_flex()
        .size(size)
        .flex_shrink_0()
        .justify_center()
        .rounded(radius);
    if icon.is_some() {
        return well.child(project_icon_image(icon, radius, cx));
    }
    let initial = name
        .trim_start()
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    well.bg(name_color(name))
        .text_color(rgb(Palette::Light.colors().card))
        .text_size(size * 0.46)
        .font_weight(FontWeight::BOLD)
        .child(initial)
}

fn fallback_fill(name: &str, glyph: f32, cx: &App) -> crate::Hsla {
    if glyph >= 1. {
        return cover_fill(cx);
    }
    let tint = name_color(name).mix_oklab(cx.theme().background, 0.8);
    if glyph <= 0. {
        return tint;
    }
    cover_fill(cx).mix_oklab(tint, glyph)
}

pub fn cover_fallback(
    name: &str,
    icon: Option<Img>,
    backdrop: Option<(Arc<RenderImage>, Bounds<f32>)>,
    glyph: f32,
    blur: f32,
    cx: &App,
) -> Div {
    let has_icon = icon.is_some();
    let initial = !has_icon || glyph < 1.;
    let badge = div()
        .relative()
        .size(FALLBACK_ICON)
        .shadow(crate::panel_shadow(cx))
        .rounded(FALLBACK_RADIUS)
        .when(initial, |badge| {
            badge.child(
                result_icon(name, None, FALLBACK_ICON, FALLBACK_RADIUS, cx).opacity(1. - glyph),
            )
        })
        .when_some(icon, |badge, image| {
            badge.child(
                result_icon(name, Some(image), FALLBACK_ICON, FALLBACK_RADIUS, cx)
                    .absolute()
                    .inset_0()
                    .opacity(glyph),
            )
        });
    project_cover_frame(None)
        .flex()
        .items_center()
        .justify_center()
        .when(blur < 1., |frame| frame.bg(fallback_fill(name, glyph, cx)))
        .when_some(backdrop, |frame, image| {
            frame.child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(blur)
                    .child(backdrop_layer(image)),
            )
        })
        .child(badge)
}

pub fn project_icon_image(image: Option<Img>, radius: Pixels, cx: &App) -> AnyElement {
    match image {
        Some(image) => image
            .size_full()
            .object_fit(ObjectFit::Contain)
            .rounded(radius)
            .into_any_element(),
        None => Icon::new(crate::DesignIcon::Package)
            .size_4()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/discover/cover.rs"]
mod tests;
