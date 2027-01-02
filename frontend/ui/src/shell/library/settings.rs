// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub use crate::prelude::*;
use crate::{ActiveTheme, App, DesignIcon, Div, FontWeight, Icon, div, h_flex, px, v_flex};

fn settings_heading(title: &'static str, icon: DesignIcon, cx: &App) -> Div {
    h_flex()
        .gap_2()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(
            Icon::new(icon)
                .size(px(17.))
                .text_color(cx.theme().muted_foreground),
        )
        .child(title)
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
    let heading = settings_heading(title, icon, cx);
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
        .gap_3()
        .px_4()
        .py_2()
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

fn platform_label(os_version: Option<&str>) -> String {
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
    format!("{platform}  {arch}")
}

pub fn settings_version(
    brand: &'static str,
    version: &'static str,
    os_version: Option<&str>,
    cx: &App,
) -> Div {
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
                    crate::Label::new(platform_label(os_version))
                        .id("settings-platform")
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                ),
        )
}

#[path = "appearance.rs"]
mod appearance;
pub use appearance::{AppearancePreview, appearance_choice};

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
