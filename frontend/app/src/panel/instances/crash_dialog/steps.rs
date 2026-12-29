// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Guide, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{ActiveTheme, App, Div, Label, h_flex, px, v_flex};

fn plan(guide: &Guide) -> [&'static str; 3] {
    let finding = guide
        .report
        .as_ref()
        .and_then(|r| r.analysis().primary.as_ref());
    if finding.is_some_and(|item| item.id == "manual-debug-crash") {
        return ["crash.debug-keys", "crash.debug-report", "crash.test-game"];
    }
    let action = finding
        .and_then(|item| item.actions.first())
        .map(String::as_str);
    let (check, change) = match action {
        Some("change-java") => ("crash.check-java", "crash.choose-java"),
        Some("raise-memory") => ("crash.check-memory", "crash.raise-memory"),
        Some("review-memory") => ("crash.check-memory", "crash.reduce-memory"),
        Some("review-mods") => ("crash.check-mods", "crash.isolate-mods"),
        Some("review-world") => ("crash.backup", "crash.inspect-copy"),
        Some("repair-installation") => ("crash.check-install", "crash.restore-install"),
        Some("update-driver") => ("crash.check-driver", "crash.install-driver"),
        _ if guide.attempt.needs_install() => ("crash.check-install", "crash.restore-install"),
        _ if guide.attempt.needs_java() => ("crash.check-java", "crash.choose-java"),
        _ if guide.attempt.startup() => ("crash.check-start", "crash.unknown-start"),
        _ if guide
            .report
            .as_ref()
            .is_some_and(|report| report.log_names().next().is_none()) =>
        {
            ("crash.check-game", "crash.unknown-start")
        }
        _ => ("crash.check-game", "crash.unknown-game"),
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

pub(super) fn suggestions(guide: &Guide, cx: &App) -> Div {
    let mut list = v_flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .gap_3()
        .pr_2()
        .debug_selector(|| "crash-steps".into());
    for (index, key) in plan(guide).into_iter().enumerate() {
        let number = Label::new(format!("{}.", index + 1))
            .id(("crash-step-number", index))
            .flex_shrink_0()
            .w(px(16.))
            .text_right()
            .text_color(cx.theme().muted_foreground);
        list = list.child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_start()
                .flex_shrink_0()
                .gap_2()
                .child(number)
                .child(
                    Label::new(tr(cx, key))
                        .id(("crash-step", index))
                        .flex_1()
                        .min_w_0(),
                ),
        );
    }
    list
}
