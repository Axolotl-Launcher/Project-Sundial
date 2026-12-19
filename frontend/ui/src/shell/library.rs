// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared surfaces for the instance library and its content page.
use crate::prelude::*;
use crate::{
    ActiveTheme, App, Button, ButtonVariants, Div, ElementId, Hsla, Palette, div, h_flex,
    linear_color_stop, linear_gradient, px, rgb, rgba,
};
use gpui_kit::component::ThemeMode;
use gpui_kit::component::{Colorize, button::ButtonCustomVariant};

pub fn surface(cx: &App) -> Hsla {
    match Palette::current(cx).mode() {
        ThemeMode::Dark => rgb(0x292b3b).into(),
        ThemeMode::Light => rgb(Palette::current(cx).colors().card).into(),
    }
}

pub fn track(cx: &App) -> Div {
    h_flex()
        .rounded(px(11.))
        .p(px(3.))
        .gap(px(2.))
        .bg(Palette::current(cx).colors().recessed())
}

pub fn tools(cx: &App) -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap_2()
        .p(px(7.))
        .rounded(px(17.))
        .bg(Palette::current(cx).colors().recessed())
}

#[derive(Clone, Copy)]
pub enum Tone {
    Plain,
    Subtle,
    Normal,
    Strong,
}

pub fn button(id: impl Into<ElementId>, tone: Tone, cx: &App) -> Button {
    let theme = cx.theme();
    let plain = matches!(tone, Tone::Plain);
    let fill = match (tone, Palette::current(cx).mode()) {
        (Tone::Plain, _) => rgba(0).into(),
        (Tone::Subtle, ThemeMode::Dark) => rgb(0x323547).into(),
        (Tone::Normal, ThemeMode::Dark) => rgb(0x41455b).into(),
        (Tone::Strong, ThemeMode::Dark) => rgb(0x505672).into(),
        (Tone::Subtle, _) => surface(cx),
        (Tone::Normal, _) => theme.secondary,
        (Tone::Strong, _) => theme.foreground.mix_oklab(theme.secondary, 0.10),
    };
    let text = if plain {
        theme.muted_foreground
    } else {
        theme.foreground
    };
    let variant = ButtonCustomVariant::new(cx)
        .color(fill)
        .foreground(text)
        .hover(if plain {
            theme.foreground.opacity(0.08)
        } else {
            theme.foreground.mix_oklab(fill, 0.08)
        })
        .active(theme.secondary_active);
    Button::new(id)
        .custom(variant)
        .when(!plain, |b| b.bg(fill))
        .h(px(36.))
        .rounded(px(10.))
        .px_3()
        .content_gap(px(7.))
        .icon_size(px(15.))
}

/// Square actions keep their own inset and glyph size even in a dense toolbar.
pub fn icon_button(
    id: &'static str,
    icon: crate::DesignIcon,
    label: &'static str,
    cx: &App,
) -> Button {
    crate::controls::icon_action(
        button(id, Tone::Subtle, cx).px_0(),
        icon,
        label,
        (px(38.), px(18.)),
        cx,
    )
    .rounded(px(11.))
    .flex_shrink_0()
    .debug_selector(move || id.into())
}

pub fn choice(id: impl Into<ElementId>, selected: bool, cx: &App) -> Button {
    button(id, if selected { Tone::Strong } else { Tone::Plain }, cx)
        .toggled(selected)
        .h(px(27.))
        .rounded(px(8.))
        .px_3()
}

pub fn banner_shade() -> Div {
    div().absolute().inset_0().bg(linear_gradient(
        180.,
        linear_color_stop(rgba(0x0d102000), 0.05),
        linear_color_stop(rgba(0x0d1020ec), 1.),
    ))
}

pub fn banner_text() -> Hsla {
    rgb(0xf6f7ff).into()
}

/// A block landscape for local instances with no catalog artwork.
pub fn landscape(name: &str) -> Div {
    let seed = name.bytes().fold(0usize, |n, b| {
        n.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    let (sky, horizon, far, near) = match seed % 4 {
        0 => (0x626ba9, 0xffc599, 0x88677a, 0x343652),
        1 => (0x649ccd, 0xffdfbb, 0x5b8890, 0x284b55),
        2 => (0x735d9d, 0xffadc4, 0x905e92, 0x433556),
        _ => (0x6398c2, 0xd1effa, 0x66909f, 0x264662),
    };
    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .rounded_t(crate::discover_card::COVER_RADIUS)
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgb(sky), 0.),
            linear_color_stop(rgb(horizon), 0.77),
        ))
        .child(
            div()
                .absolute()
                .top(crate::relative(0.28))
                .left(crate::relative(0.62))
                .size(px(26.))
                .bg(rgb(0xffedc7)),
        )
        .child(
            crate::canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    draw_ridges(bounds, window, seed, far, near);
                },
            )
            .absolute()
            .inset_0(),
        )
}
fn draw_ridges(
    bounds: crate::Bounds<crate::Pixels>,
    window: &mut crate::Window,
    seed: usize,
    far: u32,
    near: u32,
) {
    let step = bounds.size.width / 48.;
    for (layer, color) in [(0, far), (1, near)] {
        for x in 0..48 {
            let phase = ((x + seed % 37 + layer * 11) as f32) * 0.23;
            let units =
                (phase.sin() * 3. + (phase * 2.4).cos() * 1.6).round() + 11. - layer as f32 * 5.;
            let h = bounds.size.height * (units / 24.);
            let start = crate::point(bounds.left() + step * x, bounds.bottom() - h);
            let width = (step + px(0.5)).min(bounds.right() - start.x);
            window.paint_quad(crate::fill(
                crate::Bounds::new(start, crate::size(width, h)),
                rgb(color),
            ));
        }
    }
}

/// Shared grouping and heading for launcher and instance preferences.
pub fn settings_group(title: &'static str, icon: crate::DesignIcon, cx: &App) -> Div {
    crate::v_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap_4()
        .rounded(px(15.))
        .p_4()
        .bg(surface(cx))
        .child(
            h_flex()
                .gap_2()
                .text_sm()
                .font_weight(crate::FontWeight::SEMIBOLD)
                .child(
                    crate::Icon::new(icon)
                        .size(px(17.))
                        .text_color(cx.theme().muted_foreground),
                )
                .child(title),
        )
}

pub fn settings_row(label: &'static str, control: impl crate::IntoElement) -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .justify_between()
        .child(div().text_sm().min_w_0().flex_1().child(label))
        .child(control)
}
