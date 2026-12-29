// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Guide, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, ButtonVariants, DesignIcon, Div, FontWeight, Icon, Label, Progress,
    Sizable, Window, div, h_flex, px, v_flex,
};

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

pub(super) fn checklist(guide: &Guide, window: &mut Window, cx: &mut App) -> Div {
    let completed = guide.attempt.completed.get();
    let count = completed.iter().filter(|done| **done).count();
    let heading = if window.viewport_size().width < super::SPLIT_WIDTH {
        "crash.track-steps"
    } else {
        "crash.guide"
    };
    let header = h_flex()
        .justify_between()
        .w_full()
        .child(Label::new(tr(cx, heading)).font_weight(FontWeight::BOLD))
        .child(
            Label::new(format!("{count} / 3"))
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        );
    let meter = Progress::new("crash-steps-progress")
        .with_size(px(4.))
        .color(cx.theme().primary)
        .accessibility_label(tr(cx, "crash.guide"))
        .value(100. * count as f32 / completed.len() as f32);
    let mut column = v_flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .gap_2()
        .p_1()
        .pr_2()
        .debug_selector(|| "crash-steps".into())
        .child(header)
        .child(meter);
    for (index, key) in plan(guide).into_iter().enumerate() {
        let progress = guide.attempt.completed.clone();
        let label = tr(cx, key);
        column = column.child(
            Button::new(("crash-step", index))
                .ghost()
                .w_full()
                .h_auto()
                .p_0()
                .flex_shrink_0()
                .toggled(completed[index])
                .accessibility_label(label)
                .debug_selector(move || format!("crash-step-{index}"))
                .child(step_content(label, index, completed[index], window, cx))
                .on_click(move |_, window, _| {
                    let mut done = progress.get();
                    done[index] = !done[index];
                    progress.set(done);
                    window.refresh();
                }),
        );
    }
    column
}

fn step_content(
    label: &'static str,
    index: usize,
    done: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap_3()
        .px_1()
        .py_2()
        .text_color(cx.theme().foreground)
        .child(marker(index, done, window, cx))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .whitespace_normal()
                .text_base()
                .child(label),
        )
}

fn marker(index: usize, done: bool, window: &mut Window, cx: &mut App) -> Div {
    let amount = super::transition_progress(format!("crash-step-marker-{index}"), done, window, cx);
    let number = h_flex()
        .absolute()
        .inset_0()
        .justify_center()
        .opacity(1. - amount)
        .child((index + 1).to_string());
    let check = h_flex()
        .absolute()
        .inset_0()
        .justify_center()
        .opacity(amount)
        .text_color(cx.theme().primary_foreground)
        .child(Icon::new(DesignIcon::Check).size(px(11. + 5. * amount)));
    h_flex()
        .justify_center()
        .flex_shrink_0()
        .rounded_full()
        .size(px(26.))
        .font_weight(FontWeight::BOLD)
        .bg(cx
            .theme()
            .secondary
            .blend(cx.theme().primary.opacity(amount)))
        .border_1()
        .border_color(cx.theme().input.blend(cx.theme().primary.opacity(amount)))
        .child(div().relative().size(px(18.)).child(number).child(check))
}
