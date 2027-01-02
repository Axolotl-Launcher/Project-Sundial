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
    let choice = finding
        .and_then(|item| item.actions.first())
        .and_then(|action| action_steps(action));
    let (check, change) = choice.unwrap_or_else(|| fallback_steps(guide));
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

fn action_steps(action: &str) -> Option<(&'static str, &'static str)> {
    [
        ("change-java", "crash.check-java", "crash.choose-java"),
        ("raise-memory", "crash.check-memory", "crash.raise-memory"),
        ("review-memory", "crash.check-memory", "crash.reduce-memory"),
        ("review-mods", "crash.check-mods", "crash.isolate-mods"),
        ("review-world", "crash.backup", "crash.inspect-copy"),
        (
            "repair-installation",
            "crash.check-install",
            "crash.restore-install",
        ),
        (
            "update-driver",
            "crash.check-driver",
            "crash.install-driver",
        ),
    ]
    .into_iter()
    .find_map(|(id, check, change)| (action == id).then_some((check, change)))
}

fn fallback_steps(guide: &Guide) -> (&'static str, &'static str) {
    if guide.attempt.needs_install() {
        ("crash.check-install", "crash.restore-install")
    } else if guide.attempt.needs_java() {
        ("crash.check-java", "crash.choose-java")
    } else if guide.attempt.startup() {
        ("crash.check-start", "crash.unknown-start")
    } else if guide
        .report
        .as_ref()
        .is_some_and(|report| report.log_names().next().is_none())
    {
        ("crash.check-game", "crash.unknown-start")
    } else {
        ("crash.check-game", "crash.unknown-game")
    }
}

pub(super) fn without_report(guide: &Guide, cx: &App) -> (String, Option<String>) {
    let message = guide.status.message(crate::i18n::language(cx)).into_owned();
    if guide.attempt.needs_install() {
        return (tr(cx, "crash.missing-files").to_owned(), Some(message));
    }
    let detail = match &guide.status {
        crate::launches::Launch::JavaRequired { reason, .. } => reason.clone(),
        _ => None,
    };
    (message, detail)
}

pub(super) fn action_label(action: &str, cx: &App) -> Option<String> {
    let key = match action {
        "raise-memory" => "crash.action.raise-memory",
        "review-memory" => "crash.action.review-memory",
        "change-java" => "crash.action.change-java",
        "review-mods" => "crash.action.review-mods",
        "repair-installation" => "crash.action.repair-installation",
        "update-driver" => "crash.action.update-driver",
        "review-world" => "crash.action.review-world",
        "none" => return None,
        _ => return None,
    };
    Some(tr(cx, key).to_owned())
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

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/steps.rs"]
mod tests;
