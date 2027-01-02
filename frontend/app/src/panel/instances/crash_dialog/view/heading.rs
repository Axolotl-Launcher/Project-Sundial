// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::Guide;
use crate::i18n::{interpolate, language, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, DesignIcon, Div, FontWeight, Icon, Label, div, h_flex, px, quiet_tooltip,
    v_flex,
};

pub(super) fn heading(guide: &Guide, wide: bool, cx: &App) -> Div {
    let title = tr(
        cx,
        if guide.attempt.startup() {
            "crash.start-title"
        } else {
            "crash.game-title"
        },
    );
    let name = guide.label.clone();
    v_flex()
        .gap_1()
        .flex_shrink_0()
        .min_w_0()
        .pr_8()
        .child(
            h_flex()
                .gap_2()
                .child(
                    Icon::new(DesignIcon::CircleAlert)
                        .size(px(22.))
                        .text_color(cx.theme().danger),
                )
                .child(
                    Label::new(title)
                        .min_w_0()
                        .flex_1()
                        .text_xl()
                        .font_weight(FontWeight::BOLD),
                )
                .children(cause_count(guide, cx)),
        )
        .child(
            h_flex()
                .gap_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(
                    div()
                        .id("crash-instance")
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .child(name.clone())
                        .tooltip(move |window, cx| quiet_tooltip(name.clone(), window, cx)),
                )
                .children(status(guide, wide, cx)),
        )
}

fn cause_count(guide: &Guide, cx: &App) -> Option<Label> {
    let analysis = guide.report.as_ref()?.analysis();
    let count = analysis.secondary.len() + usize::from(analysis.primary.is_some());
    if count < 2 {
        return None;
    }
    let text = interpolate(
        tr(cx, "crash.cause-count"),
        &[("count", &count.to_string())],
    );
    Some(
        Label::new(text)
            .text_sm()
            .text_color(cx.theme().muted_foreground),
    )
}

fn status(guide: &Guide, wide: bool, cx: &App) -> Option<impl IntoElement + use<>> {
    guide.report.as_ref()?;
    let message = guide.status.message(language(cx)).into_owned();
    let label = if wide {
        message.clone()
    } else {
        guide
            .status
            .exit_detail(language(cx))
            .unwrap_or_else(|| message.clone())
    };
    Some(
        div()
            .id("crash-status")
            .max_w(axlauncher_ui::relative(0.62))
            .truncate()
            .child(label)
            .tooltip(move |window, cx| quiet_tooltip(message.clone(), window, cx)),
    )
}
