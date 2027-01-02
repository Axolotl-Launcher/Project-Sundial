// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::controls::actions::{Tone, button};
use crate::prelude::*;
use crate::{
    ActiveTheme, App, Button, DesignIcon, Div, FontWeight, Icon, NavigationLayout, Palette, div,
    h_flex, linear_color_stop, linear_gradient, px, rgb, v_flex,
};

use crate::tokens::{APPEARANCE_CHOICE_WIDTH, APPEARANCE_SAMPLE_HEIGHT, APPEARANCE_SAMPLE_RADIUS};

#[derive(Clone, Copy)]
pub enum AppearancePreview {
    Theme(Palette),
    System,
    Navigation(NavigationLayout),
}

pub fn appearance_choice(
    id: &'static str,
    label: &'static str,
    preview: AppearancePreview,
    selected: bool,
    cx: &App,
) -> Button {
    let colors = Palette::active(cx);
    let sample = match preview {
        AppearancePreview::Theme(palette) => theme_sample(palette, cx),
        AppearancePreview::System => system_sample(cx),
        AppearancePreview::Navigation(layout) => navigation_sample(layout, cx),
    };
    let caption = choice_caption(label, selected, cx);
    button(id, Tone::Plain, cx)
        .accessibility_label(label)
        .toggled(selected)
        .flex_shrink_0()
        .w(APPEARANCE_CHOICE_WIDTH)
        .p_0()
        .h_auto()
        .rounded(crate::LIST_ROW_RADIUS)
        .border_2()
        .border_color(if selected {
            cx.theme().primary
        } else {
            cx.theme().border
        })
        .bg(if selected {
            rgb(colors.project_selected).into()
        } else {
            colors.recessed()
        })
        .child(v_flex().w_full().p_1().gap_1().child(sample).child(caption))
}

fn choice_caption(label: &'static str, selected: bool, cx: &App) -> Div {
    let colors = Palette::active(cx);
    h_flex()
        .h_5()
        .justify_center()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(if selected {
            colors.accent_text
        } else {
            colors.icon_button_foreground
        }))
        .when(selected, |row| {
            row.gap_1().child(Icon::new(DesignIcon::Check).size_3())
        })
        .child(label)
}

fn sample_frame() -> Div {
    h_flex()
        .w_full()
        .h(APPEARANCE_SAMPLE_HEIGHT)
        .rounded(APPEARANCE_SAMPLE_RADIUS)
}

fn theme_sample(palette: Palette, cx: &App) -> Div {
    let colors = palette.resolved(cx);
    let icon = match palette {
        Palette::Dark => DesignIcon::Moon,
        Palette::Light => DesignIcon::Sun,
    };
    sample_frame()
        .bg(rgb(colors.workspace))
        .justify_center()
        .child(Icon::new(icon).size_5().text_color(rgb(colors.accent_text)))
}

fn system_sample(cx: &App) -> Div {
    let dark = Palette::Dark.resolved(cx);
    let light = Palette::Light.resolved(cx);
    let split = linear_gradient(
        45.,
        linear_color_stop(rgb(dark.workspace), 0.495),
        linear_color_stop(rgb(light.workspace), 0.505),
    );
    sample_frame()
        .bg(split)
        .justify_between()
        .px_2()
        .py_1p5()
        .child(
            div().self_end().child(
                Icon::new(DesignIcon::Moon)
                    .size_4()
                    .text_color(rgb(dark.accent_text)),
            ),
        )
        .child(
            div().self_start().child(
                Icon::new(DesignIcon::Sun)
                    .size_4()
                    .text_color(rgb(light.accent_text)),
            ),
        )
}

fn navigation_sample(layout: NavigationLayout, cx: &App) -> Div {
    let colors = Palette::active(cx);
    let top = layout.is_top();
    let accent = rgb(colors.accent_text);
    let muted = rgb(colors.icon_button_foreground);
    let menu = if top { h_flex() } else { v_flex() }
        .justify_center()
        .items_center()
        .gap_1()
        .children(
            [accent, muted, muted]
                .into_iter()
                .map(|ink| div().size_1().rounded_full().bg(ink)),
        );
    sample_frame()
        .bg(rgb(colors.sidebar))
        .when(top, |sample| sample.flex_col())
        .p_1()
        .gap_1()
        .child(menu)
        .child(navigation_page(colors))
}

fn navigation_page(colors: &crate::palette_colors::Colors) -> Div {
    let accent = rgb(colors.accent_text);
    let muted = rgb(colors.icon_button_foreground);
    v_flex()
        .size_full()
        .p_1p5()
        .gap_1()
        .rounded_sm()
        .bg(rgb(colors.workspace))
        .child(div().h(px(3.)).w_5().rounded_sm().bg(accent))
        .child(div().h(px(2.)).w_full().rounded_sm().bg(muted).opacity(0.5))
}
