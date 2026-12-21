// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared surfaces for the instance library and its content page.
use crate::prelude::*;
use crate::{
    ActiveTheme, App, Button, ButtonVariants, DesignIcon, Div, ElementId, FontWeight, Hsla, Icon,
    Palette, div, h_flex, linear_color_stop, linear_gradient, px, rgb, rgba, v_flex,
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
    settings_group_with_actions(title, icon, None::<Div>, cx)
}

pub fn settings_group_with_actions(
    title: &'static str,
    icon: DesignIcon,
    actions: Option<impl crate::IntoElement>,
    cx: &App,
) -> Div {
    let heading = h_flex()
        .gap_2()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(
            Icon::new(icon)
                .size(px(17.))
                .text_color(cx.theme().muted_foreground),
        )
        .child(title);
    let heading = match actions {
        Some(actions) => h_flex()
            .justify_between()
            .flex_wrap()
            .gap_2()
            .child(heading)
            .child(actions),
        None => heading,
    };
    crate::v_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap_4()
        .rounded(px(15.))
        .p_4()
        .bg(surface(cx))
        .child(heading)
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

pub fn settings_version(
    brand: &'static str,
    version: &'static str,
    os_version: Option<&str>,
    cx: &App,
) -> Div {
    let platform = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let platform = match os_version {
        Some(version) => format!("{platform} {version}"),
        None => platform.to_owned(),
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "ARM64",
        other => other,
    };
    h_flex()
        .flex_shrink_0()
        .mx_3()
        .py_3()
        .gap_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            crate::img(crate::shell::BRAND_MARK.clone())
                .size_9()
                .flex_shrink_0(),
        )
        .child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{brand} {version}")),
                )
                .child(
                    crate::Label::new(format!("{platform}  {arch}"))
                        .id("settings-platform")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                ),
        )
}

/// The preview keeps its own palette when the surrounding window changes theme.
pub fn theme_choice(
    id: &'static str,
    label: &'static str,
    palette: Palette,
    selected: bool,
    cx: &App,
) -> Button {
    let colors = palette.colors();
    let icon = match palette {
        Palette::Dark => DesignIcon::Moon,
        Palette::Light => DesignIcon::Sun,
    };
    let accent = rgb(colors.accent_text);
    let muted = rgb(colors.icon_button_foreground);
    let caption = h_flex()
        .gap_2()
        .px_1()
        .h_7()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(muted)
        .child(Icon::new(icon).size_4())
        .child(div().flex_1().min_w_0().child(label))
        .when(selected, |row| {
            row.child(
                h_flex()
                    .size_5()
                    .justify_center()
                    .rounded_full()
                    .bg(accent)
                    .child(
                        Icon::new(DesignIcon::Check)
                            .size_4()
                            .text_color(colors.recessed()),
                    ),
            )
        });
    button(id, Tone::Plain, cx)
        .accessibility_label(label)
        .toggled(selected)
        .flex_1()
        .min_w_0()
        .px_0()
        .py_0()
        .h_auto()
        .border_2()
        .border_color(if selected {
            cx.theme().primary
        } else {
            cx.theme().border
        })
        .bg(colors.recessed())
        .child(
            v_flex()
                .w_full()
                .gap_1()
                .p_2()
                .child(theme_sample(palette))
                .child(caption),
        )
}

fn theme_sample(palette: Palette) -> Div {
    let colors = palette.colors();
    let accent = rgb(colors.accent_text);
    let muted = rgb(colors.icon_button_foreground);
    let title = h_flex()
        .h_4()
        .px_2()
        .gap_1()
        .rounded_t_md()
        .bg(rgb(colors.toolbar))
        .children([accent, muted, muted].map(|color| div().size_1().rounded_full().bg(color)));
    let rail = v_flex()
        .gap_1()
        .children([accent, muted, muted, muted].map(|color| div().size_3().rounded_sm().bg(color)));
    let art = div()
        .flex_1()
        .h_full()
        .rounded_md()
        .overflow_hidden()
        .child(landscape("Axolotl-2.0"));
    v_flex()
        .rounded_md()
        .bg(rgb(colors.card))
        .child(title)
        .child(h_flex().p_1p5().gap_2().h_20().child(rail).child(art))
}

pub fn preference_row(
    label: impl crate::IntoElement,
    control: impl crate::IntoElement,
    cx: &App,
) -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .min_h_12()
        .gap_3()
        .py_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(div().flex_1().min_w_0().text_sm().child(label))
        .child(control)
}
