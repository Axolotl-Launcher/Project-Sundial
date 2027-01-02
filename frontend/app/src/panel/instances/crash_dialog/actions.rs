// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Action, Guide, Handler, share};
use crate::i18n::{language, tr};
use crate::launches::Launch;
use axlauncher_core::desktop::diagnostics::{self, RunReport};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, AsyncApp, ClipboardItem, DesignIcon, Div, Label,
    NotificationType, QuietMenuItem, Window, WindowExt, h_flex, library, primary_button, px,
    quiet_dropdown, quiet_toast, secondary_button, v_flex,
};
use std::fmt::Display;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

fn destination(report: &RunReport) -> Option<(Action, &'static str)> {
    let Some(finding) = &report.analysis().primary else {
        return Some((Action::Settings, "instance-settings.title"));
    };
    finding.actions.iter().find_map(|s| match s.as_str() {
        "change-java" => Some((Action::Java, "crash.java")),
        "raise-memory" | "review-memory" => Some((Action::Settings, "crash.memory")),
        "review-mods" => Some((Action::Mods, "crash.mods")),
        "review-world" => Some((Action::Worlds, "crash.worlds")),
        _ => None,
    })
}

pub(super) fn buttons(guide: &Guide, window: &Window, cx: &App) -> Div {
    let handle = window.window_handle();
    let row = h_flex()
        .gap_2()
        .w_full()
        .flex_shrink_0()
        .flex_wrap()
        .debug_selector(|| "crash-actions".into());
    let Some(action) = guide.action.clone() else {
        return sample_buttons(guide, row.justify_end(), cx);
    };
    let Some(report) = guide.report.clone() else {
        return fallback_buttons(guide, action, row.justify_end(), cx);
    };
    let target = destination(&report);
    let has_logs = report.log_names().next().is_some();
    let mut tools = h_flex()
        .flex_1()
        .gap_1()
        .child(more(guide, report.clone(), cx));
    let export = move |_: &axlauncher_ui::ClickEvent, _: &mut Window, cx: &mut App| {
        choose_export_path(report.clone(), handle, cx)
    };
    let retry = action.clone();
    let retry = secondary_button("crash-retry", false, cx)
        .label(tr(cx, "crash.retry"))
        .on_click(move |_, window, cx| retry(Action::Retry, window, cx));
    let primary = if let Some((target, label)) = target {
        tools = tools.when(has_logs, |tools| {
            tools.child(
                library::icon_button(
                    "crash-export",
                    DesignIcon::Download,
                    tr(cx, "crash.export"),
                    cx,
                )
                .size(px(36.))
                .on_click(export),
            )
        });
        primary_button("crash-resolve", false, cx)
            .label(tr(cx, label))
            .on_click(move |_, window, cx| action(target, window, cx))
    } else {
        primary_button("crash-export", false, cx)
            .icon(DesignIcon::Download)
            .label(tr(cx, "crash.export"))
            .on_click(export)
    };
    row.child(tools).child(retry).child(primary)
}

fn sample_buttons(guide: &Guide, row: Div, cx: &App) -> Div {
    let Some(report) = guide.report.clone() else {
        return row;
    };
    let status = guide.status.clone();
    let label = destination(&report).map_or("crash.export", |(_, label)| label);
    row.child(
        library::icon_button(
            "crash-copy-sample",
            DesignIcon::Copy,
            tr(cx, "crash.copy-summary"),
            cx,
        )
        .size(px(36.))
        .on_click(move |_, window, cx| {
            copy_text(diagnosis_summary(&status, &report, cx), window, cx);
        }),
    )
    .child(secondary_button("crash-retry", true, cx).label(tr(cx, "crash.retry")))
    .child(primary_button("crash-resolve", true, cx).label(tr(cx, label)))
}

pub(super) fn no_log_output(guide: &Guide, cx: &App) -> Div {
    if guide.action.is_none() {
        return v_flex().child(Label::new(tr(cx, "crash.preview-silent")));
    }
    let message = Label::new(tr(cx, "crash.no-log-output"))
        .id("crash-no-log-output")
        .text_color(cx.theme().muted_foreground);
    let body = v_flex().gap_3().child(message);
    let Some(report) = guide.report.clone().filter(|r| destination(r).is_some()) else {
        return body;
    };
    let export = secondary_button("crash-export-no-log", false, cx)
        .icon(DesignIcon::Download)
        .label(tr(cx, "crash.export"))
        .on_click(move |_, window, cx| {
            choose_export_path(report.clone(), window.window_handle(), cx);
        });
    body.child(h_flex().child(export))
}

fn fallback_buttons(guide: &Guide, main: Handler, row: Div, cx: &App) -> Div {
    let (primary, secondary) = if guide.attempt.needs_java() {
        ((Action::Java, "crash.java"), (Action::Retry, "crash.retry"))
    } else {
        (
            (Action::Retry, "crash.retry"),
            (Action::Settings, "instance-settings.title"),
        )
    };
    let other = main.clone();
    row.child(
        secondary_button("crash-secondary", false, cx)
            .label(tr(cx, secondary.1))
            .on_click(move |_, window, cx| other(secondary.0, window, cx)),
    )
    .child(
        primary_button("crash-primary", false, cx)
            .label(tr(cx, primary.1))
            .on_click(move |_, window, cx| main(primary.0, window, cx)),
    )
}

fn more(guide: &Guide, report: Arc<RunReport>, cx: &App) -> AnyElement {
    let trigger = library::icon_button(
        "crash-more",
        DesignIcon::Ellipsis,
        tr(cx, "instances.more"),
        cx,
    )
    .size(px(36.));
    let status = guide.status.clone();
    quiet_dropdown(trigger, Anchor::BottomLeft, false, move |menu, _, cx| {
        let has_logs = report.log_names().next().is_some();
        let log = report
            .has_console_output()
            .then(|| report.console_log().to_path_buf());
        let upload = report.clone();
        let summary = report.clone();
        let status = status.clone();
        menu.item(
            QuietMenuItem::new(tr(cx, "crash.copy-summary"))
                .icon(DesignIcon::Copy)
                .on_click(move |window, cx| {
                    copy_text(diagnosis_summary(&status, &summary, cx), window, cx);
                }),
        )
        .when_some(log, |menu, log| {
            menu.item(
                QuietMenuItem::new(tr(cx, "crash.open-log"))
                    .icon(DesignIcon::FileText)
                    .on_click(move |_, cx| cx.open_with_system(&log)),
            )
        })
        .separator()
        .when(has_logs, |menu| {
            menu.item(
                QuietMenuItem::new(tr(cx, "crash.upload"))
                    .icon(DesignIcon::Upload)
                    .on_click(move |window, cx| share::prepare_bundle(upload.clone(), window, cx)),
            )
        })
        .item(
            QuietMenuItem::new(tr(cx, "log-share.history"))
                .icon(DesignIcon::Clock)
                .on_click(share::open_history),
        )
    })
}

fn diagnosis_summary(status: &Launch, report: &RunReport, cx: &App) -> String {
    let mut lines = Vec::new();
    if matches!(
        status,
        Launch::StartupFailed { .. } | Launch::Crashed { .. }
    ) {
        lines.push(status.message(language(cx)).into_owned());
    }
    let analysis = report.analysis();
    if let Some(finding) = &analysis.primary {
        lines.push(tr(cx, finding.title_key).to_owned());
        lines.push(tr(cx, finding.body_key).to_owned());
    } else if analysis.secondary.is_empty() {
        lines.push(tr(cx, "crash.unrecognized").to_owned());
    }
    if let Some(excerpt) = report.primary_excerpt() {
        lines.push(if let Some(at) = report.primary_location() {
            format!("{}:{} · {excerpt}", at.name, at.line)
        } else {
            excerpt
        });
    }
    for finding in &analysis.secondary {
        lines.push(super::possible_cause(finding.title_key, cx));
        lines.push(tr(cx, finding.body_key).to_owned());
    }
    <[_]>::join(&lines, "\n")
}

fn copy_text(text: String, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    window.push_notification(
        quiet_toast(
            NotificationType::Info,
            tr(cx, "crash.copied").to_owned(),
            cx,
        ),
        cx,
    );
}

fn choose_export_path(
    report: Arc<RunReport>,
    handle: axlauncher_ui::AnyWindowHandle,
    cx: &mut App,
) {
    let Some(directory) = report.console_log().parent() else {
        return;
    };
    let selection = cx.prompt_for_new_path(directory, Some(diagnostics::EXPORT_FILENAME));
    cx.spawn(async move |cx| {
        let result = export_after_selection(selection, report, cx).await;
        if let Some(result) = result {
            notify_export_result(handle, result, cx);
        }
    })
    .detach();
}

async fn export_after_selection<F, PromptError, SelectionError>(
    selection: F,
    report: Arc<RunReport>,
    cx: &mut AsyncApp,
) -> Option<Result<(), String>>
where
    F: Future<Output = Result<Result<Option<PathBuf>, SelectionError>, PromptError>>,
    PromptError: Display,
    SelectionError: Display,
{
    let destination = match selection.await {
        Ok(Ok(Some(destination))) => destination,
        Ok(Ok(None)) => return None,
        Ok(Err(error)) => return Some(Err(error.to_string())),
        Err(error) => return Some(Err(error.to_string())),
    };
    Some(
        cx.background_spawn(async move {
            axlauncher_core::desktop::diagnostics::export(&report, &destination)
        })
        .await,
    )
}

fn notify_export_result(
    handle: axlauncher_ui::AnyWindowHandle,
    result: Result<(), String>,
    cx: &mut AsyncApp,
) {
    if let Err(error) = cx.update_window(handle, move |_, window, cx| {
        let (kind, message) = match result {
            Ok(()) => (NotificationType::Info, tr(cx, "crash.exported").to_owned()),
            Err(error) => (NotificationType::Error, error),
        };
        window.push_notification(quiet_toast(kind, message, cx), cx);
    }) {
        tracing::debug!(%error, "crash dialog window closed before diagnostics export completed");
    }
}
