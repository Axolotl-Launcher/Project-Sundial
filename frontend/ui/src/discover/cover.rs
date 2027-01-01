// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use crate::{
    ActiveTheme, AnyElement, App, Bounds, Corners, Div, FontWeight, Icon, ImageSource, Img,
    InteractiveElement, IntoElement, ObjectFit, Palette, ParentElement, Pixels, RenderImage,
    Styled, StyledImage, canvas, div, h_flex, hsla, img, linear_color_stop, linear_gradient, point,
    px, rgb, size,
};
use gpui_kit::{component::Colorize, prelude::FluentBuilder};

pub(super) const COVER_HEIGHT: Pixels = px(160.);
const COMPACT_COVER_HEIGHT: Pixels = px(124.);
pub(super) const COVER_RADIUS: Pixels = px(14.);
pub(super) const COVER_BOTTOM_RADIUS: Pixels = px(4.);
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

const COVER_BRIGHTNESS: f32 = 0.88;
const COVER_SATURATION: f32 = 0.95;
const COVER_FADE: f32 = 0.45;

pub fn cover_art(image: ImageSource, top: Pixels, bottom: Pixels, cx: &App) -> Div {
    let layer = |source| {
        img(source)
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Cover)
            .rounded_t(top)
            .rounded_b(bottom)
    };
    let frame = div().relative().size_full();
    if !cx.theme().is_dark() {
        return frame.child(layer(image).id("cover-color"));
    }
    frame
        .child(layer(image.clone()).id("cover-color"))
        .child(
            layer(image)
                .grayscale(true)
                .opacity(1. - COVER_SATURATION)
                .id("cover-grayscale"),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_t(top)
                .rounded_b(bottom)
                .bg(crate::Hsla::from(rgb(0)).opacity(1. - COVER_BRIGHTNESS)),
        )
}

fn cover_fade(color: crate::Hsla, top: Pixels, bottom: Pixels) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded_t(top)
        .rounded_b(bottom)
        .bg(linear_gradient(
            180.,
            linear_color_stop(color.opacity(0.), 1. - COVER_FADE),
            linear_color_stop(color, 1.),
        ))
}

pub fn card_cover_art(image: ImageSource, top: Pixels, bottom: Pixels, cx: &App) -> Div {
    let color = rgb(Palette::current(cx).colors().preview_surface).into();
    cover_art(image, top, bottom, cx).when(cx.theme().is_dark(), |art| {
        art.child(cover_fade(color, top, bottom))
    })
}

pub(crate) fn drawer_art(image: ImageSource, radius: Pixels, cx: &App) -> Div {
    cover_art(image, radius, radius, cx).when(cx.theme().is_dark(), |art| {
        art.child(cover_fade(cx.theme().popover, radius, radius))
    })
}

fn project_cover_frame() -> Div {
    div()
        .relative()
        .w_full()
        .h(COVER_HEIGHT)
        .flex_shrink_0()
        .overflow_hidden()
        .rounded_t(COVER_RADIUS)
        .rounded_b(COVER_BOTTOM_RADIUS)
}

pub fn project_cover(image: Option<ImageSource>, cx: &App) -> Div {
    let placeholder = image.is_none();
    project_cover_frame()
        .when(placeholder, |frame| frame.bg(cover_fill(cx)))
        .children(image.map(|image| {
            card_cover_art(image, COVER_RADIUS, COVER_BOTTOM_RADIUS, cx).id("project-cover-image")
        }))
}

pub fn instance_cover(image: Option<(ImageSource, f32)>, cx: &App) -> Div {
    project_cover_frame()
        .bg(cover_fill(cx))
        .children(image.map(|(image, opacity)| {
            card_cover_art(image, COVER_RADIUS, COVER_BOTTOM_RADIUS, cx)
                .id("project-cover-image")
                .opacity(opacity)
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

fn fallback_fill(name: &str, cx: &App) -> crate::Hsla {
    name_color(name).mix_oklab(cx.theme().background, 0.8)
}

pub fn cover_fallback(
    name: &str,
    backdrop: Option<(Img, Arc<RenderImage>, Bounds<f32>)>,
    blur: f32,
    cx: &App,
) -> Div {
    let frame = project_cover_frame()
        .flex()
        .items_center()
        .justify_center()
        .when(blur < 1., |frame| frame.bg(fallback_fill(name, cx)));
    let (frame, icon) = match backdrop {
        Some((icon, image, bounds)) => {
            let layer = div()
                .absolute()
                .inset_0()
                .opacity(blur)
                .child(backdrop_layer((image, bounds)));
            (frame.child(layer), Some(icon))
        }
        None => (frame, None),
    };
    let frame = frame.when(cx.theme().is_dark(), |frame| {
        frame.child(cover_fade(
            rgb(Palette::Dark.colors().preview_surface).into(),
            COVER_RADIUS,
            COVER_BOTTOM_RADIUS,
        ))
    });
    frame.child(
        result_icon(name, icon, FALLBACK_ICON, FALLBACK_RADIUS, cx)
            .id("cover-fallback-icon")
            .shadow(crate::panel_shadow(cx)),
    )
}

pub fn project_icon_image(image: Option<Img>, radius: Pixels, cx: &App) -> AnyElement {
    match image {
        Some(image) => image
            .id("project-icon-image")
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
