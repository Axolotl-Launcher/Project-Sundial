// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Guide, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, ButtonVariants, FontWeight, Label, h_flex, px, v_flex,
};

fn plan(guide: &Guide) -> [&'static str; 3] {
    let finding = guide
        .report
        .as_ref()
        .and_then(|r| r.analysis().primary.as_ref());
    let check = match finding.and_then(|f| f.actions.first()).map(String::as_str) {
        Some("change-java") => "crash.check-java",
        Some("review-memory" | "raise-memory") => "crash.check-memory",
        Some("review-mods") => "crash.check-mods",
        Some("review-world") => "crash.backup",
        _ if guide.attempt.needs_java() => "crash.check-java",
        _ if guide.attempt.startup() => "crash.check-start",
        _ => "crash.check-game",
    };
    let change = if let Some(finding) = finding {
        finding.body_key
    } else if guide.attempt.needs_java() {
        "crash.choose-java"
    } else if guide.attempt.startup() {
        "crash.unknown-start"
    } else {
        "crash.unknown-game"
    };
    [
        check,
        change,
        if guide.attempt.startup() {
            "crash.test-start"
        } else {
            "crash.test-game"
        },
    ]
}

pub(super) fn checklist(guide: &Guide, cx: &App) -> axlauncher_ui::Div {
    let completed = guide.attempt.completed.get();
    let count = completed.iter().filter(|done| **done).count();
    let header = h_flex()
        .justify_between()
        .w_full()
        .child(Label::new(tr(cx, "crash.guide")).font_weight(FontWeight::BOLD))
        .child(
            Label::new(format!("{count} / 3"))
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        );
    let mut column = v_flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .gap_4()
        .p_1()
        .pr_2()
        .debug_selector(|| "crash-steps".into())
        .child(header);
    for (index, key) in plan(guide).into_iter().enumerate() {
        let progress = guide.attempt.completed.clone();
        let step = Button::new(("crash-step", index))
            .ghost()
            .size(px(26.))
            .rounded(px(13.))
            .p_0()
            .toggled(completed[index])
            .accessibility_label(tr(cx, key))
            .child(Label::new((index + 1).to_string()).font_weight(FontWeight::BOLD))
            .when(completed[index], |step| {
                step.bg(cx.theme().primary)
                    .text_color(cx.theme().primary_foreground)
            })
            .when(!completed[index], |step| step.bg(cx.theme().secondary))
            .on_click(move |_, window, _| {
                let mut done = progress.get();
                done[index] = !done[index];
                progress.set(done);
                window.refresh();
            });
        column = column.child(
            h_flex()
                .gap_3()
                .items_start()
                .child(step.flex_shrink_0())
                .child(Label::new(tr(cx, key)).flex_1().min_w_0()),
        );
    }
    column
}
