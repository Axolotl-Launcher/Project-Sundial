// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::prelude::*;
use crate::{
    ActiveTheme, App, Button, ButtonVariants, DesignIcon, Div, ElementId, FontWeight, Hsla, Icon,
    Palette, div, h_flex, linear_color_stop, linear_gradient, px, rgb, rgba, v_flex,
};
use gpui_kit::component::{Colorize, button::ButtonCustomVariant};

pub fn surface(cx: &App) -> Hsla {
    cx.theme().group_box
}

pub fn track(cx: &App) -> Div {
    h_flex()
        .rounded(px(11.))
        .p(px(3.))
        .gap(px(2.))
        .bg(cx.theme().tab_bar_segmented)
        .shadow(crate::surfaces::track_outline(cx))
}

pub fn tools(cx: &App) -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap_2()
        .p(px(7.))
        .rounded(px(17.))
        .bg(cx.theme().tab_bar_segmented)
        .shadow(crate::surfaces::track_outline(cx))
}

#[derive(Clone, Copy)]
pub enum Tone {
    Plain,
    Subtle,
    Normal,
    Strong,
    Primary,
}

const LABEL_GAP: crate::Pixels = px(7.);
const LEADING_ICON: crate::Pixels = px(15.);
const BUTTON_INSET: crate::Pixels = px(12.);

pub fn icon_label_inset() -> crate::Pixels {
    BUTTON_INSET * 2. + LABEL_GAP + LEADING_ICON + px(2.)
}

pub fn button(id: impl Into<ElementId>, tone: Tone, cx: &App) -> Button {
    let theme = cx.theme();
    let raised = |button: Button, fill: Hsla| {
        let variant = ButtonCustomVariant::new(cx)
            .color(fill)
            .foreground(theme.foreground)
            .hover(theme.foreground.mix_oklab(fill, 0.07))
            .active(theme.secondary_active);
        button
            .custom(variant)
            .bg(fill)
            .shadow(crate::control_shadow(cx))
    };
    let button = Button::new(id);
    let button = match tone {
        Tone::Primary => button.primary(),
        Tone::Plain => button.ghost().text_color(theme.sidebar_foreground),
        Tone::Subtle => raised(button, surface(cx)),
        Tone::Normal => raised(button, theme.secondary),
        Tone::Strong => raised(button, rgb(Palette::current(cx).colors().toolbar).into()),
    };
    button
        .h(px(36.))
        .rounded(px(10.))
        .px(BUTTON_INSET)
        .content_gap(LABEL_GAP)
        .icon_size(LEADING_ICON)
}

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

pub fn solid_play_icon() -> Icon {
    Icon::default().data(include_bytes!("../../assets/play-solid.svg"))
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
        .shadow(crate::panel_shadow(cx))
        .child(heading)
}

pub fn settings_row_with_hint(
    title: &'static str,
    hint: &'static str,
    control: impl crate::IntoElement,
    cx: &App,
) -> Div {
    h_flex()
        .gap_3()
        .min_w_0()
        .w_full()
        .border_t_1()
        .border_color(cx.theme().border)
        .pt_3()
        .child(
            crate::v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .text_sm()
                .child(title)
                .when(!hint.is_empty(), |row| {
                    row.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(hint),
                    )
                }),
        )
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
                    crate::Label::new(format!("{brand} {version}"))
                        .id("settings-version")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    crate::Label::new(format!("{platform}  {arch}"))
                        .id("settings-platform")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                ),
        )
}

#[derive(Clone, Copy)]
pub enum AppearancePreview {
    Theme(Palette),
    Navigation(crate::NavigationLayout),
}

impl AppearancePreview {
    fn parts(self, current: Palette) -> (Palette, bool, DesignIcon) {
        match self {
            Self::Theme(Palette::Dark) => (Palette::Dark, false, DesignIcon::Moon),
            Self::Theme(Palette::Light) => (Palette::Light, false, DesignIcon::Sun),
            Self::Navigation(layout) if layout.is_top() => (current, true, DesignIcon::PanelTop),
            Self::Navigation(_) => (current, false, DesignIcon::PanelLeft),
        }
    }
}

pub fn appearance_choice(
    id: &'static str,
    label: &'static str,
    preview: AppearancePreview,
    selected: bool,
    cx: &App,
) -> Button {
    let current = Palette::current(cx);
    let colors = current.colors();
    let (palette, top, icon) = preview.parts(current);
    let accent = rgb(colors.accent_text);
    let muted = rgb(colors.icon_button_foreground);
    let caption = h_flex()
        .gap_2()
        .px_1()
        .h_7()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if selected { accent } else { muted })
        .child(Icon::new(icon).size_4())
        .child(div().flex_1().min_w_0().child(label))
        .when(selected, |row| {
            row.child(
                h_flex()
                    .size_5()
                    .justify_center()
                    .rounded_full()
                    .bg(cx.theme().primary)
                    .child(
                        Icon::new(DesignIcon::Check)
                            .size_4()
                            .text_color(cx.theme().primary_foreground),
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
        .bg(if selected {
            rgb(colors.project_selected).into()
        } else {
            colors.recessed()
        })
        .child(
            v_flex()
                .w_full()
                .gap_1()
                .p_2()
                .child(window_sample(palette, top))
                .child(caption),
        )
}

fn window_sample(palette: Palette, top: bool) -> Div {
    let colors = palette.colors();
    let accent = rgb(colors.accent_text);
    let muted = rgb(colors.icon_button_foreground);
    let marks = [accent, muted, muted, muted].map(|color| div().size_3().rounded_sm().bg(color));
    let menu = if top { h_flex() } else { v_flex() }
        .gap_1()
        .children(marks);
    let title = h_flex()
        .h_4()
        .px_2()
        .gap_1()
        .rounded_t_md()
        .bg(rgb(colors.panel_edge))
        .children([accent, muted, muted].map(|color| div().size_1().rounded_full().bg(color)));
    let art = div()
        .flex_1()
        .h_full()
        .rounded_md()
        .overflow_hidden()
        .bg(rgb(colors.workspace));
    let body = h_flex().p_1p5().gap_2().h_20();
    let (title, body) = if top {
        (
            title.child(h_flex().flex_1().justify_center().pr_5().child(menu)),
            body,
        )
    } else {
        (title, body.child(menu))
    };
    v_flex()
        .rounded_md()
        .bg(rgb(colors.pane))
        .child(title)
        .child(body.child(art))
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
