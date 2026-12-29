// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Guide, Reader, diagnostic_lines, render_finding, scroll_panel};
use crate::i18n::{interpolate, language, tr};
use axlauncher_core::desktop::diagnostics::RunReport;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, DesignIcon, Div, Entity, FontWeight, Icon, Label, Window,
    compact_secondary_button, div, h_flex, open_quiet_dialog, px, quiet_tooltip, v_flex,
};
use std::sync::Arc;

pub(super) fn heading(guide: &Guide, reader: Option<&Entity<Reader>>, wide: bool, cx: &App) -> Div {
    let title = tr(
        cx,
        if guide.attempt.startup() {
            "crash.start-title"
        } else {
            "crash.game-title"
        },
    );
    let name = guide.label.clone();
    let more = guide
        .report
        .as_ref()
        .zip(reader)
        .and_then(|(report, reader)| details_button(report, reader, cx));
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
                .children(more),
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

fn details_button(report: &Arc<RunReport>, reader: &Entity<Reader>, cx: &App) -> Option<Button> {
    let count = report.analysis().secondary.len() + report.notices().len();
    if count == 0 {
        return None;
    }
    let label = interpolate(
        tr(cx, "crash.more-findings"),
        &[("count", &count.to_string())],
    );
    let report = report.clone();
    let reader = reader.clone();
    Some(
        compact_secondary_button("crash-more-findings", false, cx)
            .label(label)
            .on_click(move |_, window, cx| details(report.clone(), reader.clone(), window, cx)),
    )
}

fn details(report: Arc<RunReport>, reader: Entity<Reader>, window: &mut Window, cx: &mut App) {
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let size = window.viewport_size();
        let body = v_flex()
            .gap_4()
            .pr_2()
            .max_h((size.height - px(180.)).clamp(px(100.), px(480.)))
            .child(
                Label::new(tr(cx, "crash.clues-hint"))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            )
            .children(
                report
                    .analysis()
                    .secondary
                    .iter()
                    .map(|finding| render_finding(&report, finding, false, &reader, cx)),
            )
            .children(diagnostic_lines(
                "crash-notice",
                report.notices().iter().map(|line| report.redact_text(line)),
            ));
        dialog
            .title(tr(cx, "crash.clues"))
            .width((size.width - px(48.)).min(px(640.)))
            .child(scroll_panel("crash-clues", body))
    });
}
