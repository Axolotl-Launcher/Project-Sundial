// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::{Arc, LazyLock};

use crate::prelude::FluentBuilder;
use crate::{
    ActiveTheme, App, Div, FontWeight, Hsla, Image, ImageFormat, ImageSource, InteractiveElement,
    IntoElement, Palette, ParentElement, SharedString, Styled, SurfaceLevels, div, h_flex,
    linear_color_stop, linear_gradient, px, relative, rgb, tokens, v_flex,
};

static WELCOME_COVER: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Webp,
        include_bytes!("../../assets/home-cubes.webp").to_vec(),
    ))
});

const DARK_WASH: &[(f32, f32)] = &[
    (0., 0.94),
    (0.16, 0.82),
    (0.31, 0.73),
    (0.49, 0.62),
    (0.65, 0.58),
    (0.75, 0.27),
    (0.86, 0.),
];
const LIGHT_WASH: &[(f32, f32)] = &[
    (0., 0.92),
    (0.16, 0.84),
    (0.28, 0.71),
    (0.44, 0.51),
    (0.60, 0.45),
    (0.70, 0.21),
    (0.83, 0.),
];
const DARK_FADE: &[(f32, f32)] = &[
    (0.65, 0.),
    (0.76, 0.26),
    (0.86, 0.81),
    (0.94, 0.97),
    (1., 1.),
];
const LIGHT_FADE: &[(f32, f32)] = &[
    (0.65, 0.),
    (0.72, 0.06),
    (0.79, 0.36),
    (0.86, 0.82),
    (0.94, 0.97),
    (1., 1.),
];

fn home_artwork(
    artwork: Option<ImageSource>,
    empty_library: bool,
) -> Option<(ImageSource, &'static str)> {
    if empty_library {
        Some((WELCOME_COVER.clone().into(), "home-welcome-cover"))
    } else {
        artwork.map(|image| (image, "home-instance-cover"))
    }
}

pub fn home_backdrop(
    artwork: Option<ImageSource>,
    previous: Option<(ImageSource, f32)>,
    empty_library: bool,
    cx: &App,
) -> Div {
    let dark = cx.theme().is_dark();
    let Some((image, selector)) = home_artwork(artwork, empty_library) else {
        return home_gradient(cx);
    };
    let paper = cx.theme().background;
    let (horizontal, vertical) = if dark {
        (DARK_WASH, DARK_FADE)
    } else {
        (LIGHT_WASH, LIGHT_FADE)
    };
    let side = horizontal.array_windows().map(|&[(start, a), (end, b)]| {
        div()
            .w(relative(end - start))
            .h_full()
            .when(start == 0., |strip| strip.rounded_l(crate::PAGE_RADIUS))
            .bg(gradient(90., paper.opacity(a), paper.opacity(b)))
    });
    let bottom = vertical.array_windows().map(|&[(start, a), (end, b)]| {
        let to = paper.opacity(b);
        div()
            .w_full()
            .h(relative(end - start))
            .when(end == 1., |strip| {
                strip
                    .min_h(crate::PAGE_RADIUS * 2.)
                    .rounded_b(crate::PAGE_RADIUS)
            })
            .bg(gradient(180., paper.opacity(a), to))
    });
    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .absolute()
                .inset_0()
                .id(selector)
                .debug_selector(move || selector.into())
                .child(crate::cover_art(
                    image,
                    crate::PAGE_RADIUS,
                    crate::PAGE_RADIUS,
                    cx,
                )),
        )
        .when_some(previous, |layer, (old, opacity)| {
            let overlay = div()
                .id("home-previous-cover")
                .absolute()
                .inset_0()
                .opacity(opacity);
            layer.child(overlay.child(crate::cover_art(
                old,
                crate::PAGE_RADIUS,
                crate::PAGE_RADIUS,
                cx,
            )))
        })
        .child(h_flex().absolute().inset_0().children(side))
        .child(v_flex().absolute().inset_0().justify_end().children(bottom))
}

fn home_gradient(cx: &App) -> Div {
    if cx.theme().is_dark() {
        return div().absolute().inset_0();
    }
    let top = 0xFFFFFF;
    let middle = SurfaceLevels::current(cx).plate;
    let surface = || div().absolute().inset_0().rounded(crate::PAGE_RADIUS);
    surface()
        .bg(gradient(180., rgb(top).into(), middle))
        .child(surface().bg(linear_gradient(
            180.,
            linear_color_stop(cx.theme().background.opacity(0.), 0.67),
            linear_color_stop(cx.theme().background, 1.),
        )))
}

fn gradient(angle: f32, from: Hsla, to: Hsla) -> crate::Background {
    linear_gradient(
        angle,
        linear_color_stop(from, 0.),
        linear_color_stop(to, 1.),
    )
}

const DOCK_HEIGHT: crate::Pixels = px(84.);
const DOCK_RADIUS: crate::Pixels = px(20.);
const DOCK_START: crate::Pixels = px(24.);
const DOCK_END: crate::Pixels = px(20.);
const DOCK_STAT_GAP: crate::Pixels = px(28.);
const DOCK_DIVIDER_HEIGHT: crate::Pixels = px(36.);
const STAT_VALUE_TEXT: crate::Pixels = px(32.);
const STAT_VALUE_LINE: crate::Pixels = px(34.);
const STAT_UNIT_TEXT: crate::Pixels = px(14.);
const STAT_UNIT_LINE: crate::Pixels = px(20.);
const STAT_GAP: crate::Pixels = px(5.);
const CAPTION_TEXT: crate::Pixels = px(12.);
const CAPTION_LINE: crate::Pixels = px(16.);
const WELL_SIZE: crate::Pixels = px(32.);
const WELL_RADIUS: crate::Pixels = px(9.);
const VERSION_TEXT: crate::Pixels = px(128.);
const VERSION_LINE: crate::Pixels = px(118.);
const VERSION_GAP: crate::Pixels = px(10.);
const VERSION_NAME_TEXT: crate::Pixels = px(15.);
const VERSION_NAME_LINE: crate::Pixels = px(20.);
const LOADER_MARK: crate::Pixels = px(20.);
const AVATAR_SIZE: crate::Pixels = px(44.);
const AVATAR_RADIUS: crate::Pixels = px(10.);
const DOCK_ACTIONS_GAP: crate::Pixels = px(16.);
const LOADER_TEXT: crate::Pixels = px(22.);
const LOADER_LINE: crate::Pixels = px(28.);
const LOADER_GAP: crate::Pixels = px(8.);

pub fn home_dock(cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    h_flex()
        .w_full()
        .h(DOCK_HEIGHT)
        .pl(DOCK_START)
        .pr(DOCK_END)
        .justify_between()
        .rounded(DOCK_RADIUS)
        .bg(surfaces.card)
        .border_1()
        .border_color(surfaces.border)
        .when(cx.theme().is_dark(), |dock| {
            crate::library::tile_surface(dock, DOCK_RADIUS, cx).border_color(cx.theme().transparent)
        })
}

pub fn home_stats(stats: impl IntoIterator<Item = Div>, cx: &App) -> Div {
    let divider = cx.theme().border;
    let mut group = h_flex().gap(DOCK_STAT_GAP);
    for (index, stat) in stats.into_iter().enumerate() {
        if index > 0 {
            group = group.child(div().w_px().h(DOCK_DIVIDER_HEIGHT).bg(divider));
        }
        group = group.child(stat);
    }
    group
}

pub fn home_dock_actions() -> Div {
    h_flex().items_center().gap(DOCK_ACTIONS_GAP)
}

pub fn home_account(
    avatar: impl IntoElement,
    name: impl Into<SharedString>,
    provider: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .gap_3()
        .child(
            h_flex()
                .size(AVATAR_SIZE)
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(AVATAR_RADIUS)
                .bg(rgb(colors.menu_picker_well))
                .child(avatar),
        )
        .child(
            v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_base()
                        .font_weight(tokens::SELECT_WEIGHT)
                        .text_color(cx.theme().foreground)
                        .child(name.into()),
                )
                .child(caption_text(provider, cx.theme().muted_foreground)),
        )
}

pub fn home_stat(
    value: impl Into<SharedString>,
    unit: impl Into<SharedString>,
    caption: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let colors = Palette::current(cx).colors();
    v_flex()
        .gap_0p5()
        .child(
            h_flex()
                .items_end()
                .gap(STAT_GAP)
                .child(
                    div()
                        .text_size(STAT_VALUE_TEXT)
                        .line_height(STAT_VALUE_LINE)
                        .font_weight(FontWeight::BOLD)
                        .text_color(cx.theme().foreground)
                        .child(value.into()),
                )
                .child(
                    div()
                        .text_size(STAT_UNIT_TEXT)
                        .line_height(STAT_UNIT_LINE)
                        .font_weight(tokens::SELECT_WEIGHT)
                        .text_color(rgb(colors.icon_button_foreground))
                        .child(unit.into()),
                ),
        )
        .child(caption_text(caption, cx.theme().muted_foreground))
}

fn caption_text(text: impl Into<SharedString>, color: crate::Hsla) -> Div {
    div()
        .text_size(CAPTION_TEXT)
        .line_height(CAPTION_LINE)
        .font_weight(tokens::INPUT_WEIGHT)
        .text_color(color)
        .child(text.into())
}

pub fn home_version_loader(kind: &str, name: impl Into<SharedString>, cx: &App) -> Div {
    let mark =
        crate::LoaderMark::for_kind(kind).map(|mark| crate::loader_mark(mark, LOADER_MARK, cx));
    h_flex().gap(LOADER_GAP).children(mark).child(
        div()
            .text_size(LOADER_TEXT)
            .line_height(LOADER_LINE)
            .font_weight(tokens::INPUT_WEIGHT)
            .text_color(cx.theme().foreground)
            .child(name.into()),
    )
}

pub fn home_version_block(
    art: impl IntoElement,
    name: impl Into<SharedString>,
    caption: impl Into<SharedString>,
    version: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    let well = h_flex()
        .size(WELL_SIZE)
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(WELL_RADIUS)
        .bg(surfaces.raised)
        .border_1()
        .border_color(surfaces.border)
        .child(art);
    let header = h_flex().gap(VERSION_GAP).child(well).child(
        v_flex()
            .child(
                div()
                    .text_size(VERSION_NAME_TEXT)
                    .line_height(VERSION_NAME_LINE)
                    .font_weight(tokens::SELECT_WEIGHT)
                    .text_color(cx.theme().foreground)
                    .child(name.into()),
            )
            .child(caption_text(caption, cx.theme().muted_foreground)),
    );
    v_flex().items_start().gap(VERSION_GAP).child(header).child(
        div()
            .text_size(VERSION_TEXT)
            .line_height(VERSION_LINE)
            .font_weight(FontWeight::EXTRA_BOLD)
            .text_color(cx.theme().foreground)
            .child(version.into()),
    )
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/shell/home.rs"]
mod tests;
