// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Action, Guide, share};
use crate::i18n::tr;
use axlauncher_core::desktop::diagnostics::{self, RunReport};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Anchor, AnyElement, App, AsyncApp, DesignIcon, Div, NotificationType, QuietMenuItem, Window,
    WindowExt, h_flex, library, primary_button, quiet_dropdown, quiet_toast, secondary_button,
};
use std::fmt::Display;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

fn destination(actions: &[String]) -> Option<(Action, &'static str)> {
    actions.iter().find_map(|s| match s.as_str() {
        "change-java" => Some((Action::Settings, "crash.java")),
        "raise-memory" | "review-memory" => Some((Action::Settings, "crash.memory")),
        "review-mods" => Some((Action::Mods, "crash.mods")),
        _ => None,
    })
}

pub(super) fn buttons(guide: &Guide, window: &Window, cx: &App) -> Div {
    let handle = window.window_handle();
    let action = guide.action.clone();
    let row = h_flex()
        .gap_2()
        .w_full()
        .flex_shrink_0()
        .flex_wrap()
        .debug_selector(|| "crash-actions".into());
    let Some(report) = guide.report.clone() else {
        return fallback_buttons(guide, row.justify_end(), cx);
    };
    let target = report
        .analysis()
        .primary
        .as_ref()
        .and_then(|f| destination(&f.actions));
    let row = row.child(
        axlauncher_ui::div()
            .flex_1()
            .child(more(guide, report.clone(), cx)),
    );
    let export = move |_: &axlauncher_ui::ClickEvent, _: &mut Window, cx: &mut App| {
        choose_export_path(report.clone(), handle, cx)
    };
    if let Some((target, label)) = target {
        row.child(
            secondary_button("crash-export", false, cx)
                .icon(DesignIcon::Download)
                .label(tr(cx, "crash.save"))
                .tooltip(tr(cx, "crash.export"))
                .on_click(export),
        )
        .child(
            primary_button("crash-resolve", false, cx)
                .label(tr(cx, label))
                .on_click(move |_, window, cx| action(target, window, cx)),
        )
    } else {
        let retry = guide.action.clone();
        row.child(
            secondary_button("crash-retry", false, cx)
                .label(tr(cx, "crash.retry"))
                .on_click(move |_, window, cx| retry(Action::Retry, window, cx)),
        )
        .child(
            primary_button("crash-export", false, cx)
                .icon(DesignIcon::Download)
                .label(tr(cx, "crash.export"))
                .on_click(export),
        )
    }
}

fn fallback_buttons(guide: &Guide, row: Div, cx: &App) -> Div {
    let (primary, secondary) = if guide.attempt.needs_java() {
        (
            (Action::Settings, "crash.java"),
            (Action::Retry, "crash.retry"),
        )
    } else {
        (
            (Action::Retry, "crash.retry"),
            (Action::Settings, "navigation.settings"),
        )
    };
    let main = guide.action.clone();
    let other = guide.action.clone();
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
    );
    let retry = guide.action.clone();
    quiet_dropdown(
        trigger,
        Anchor::BottomLeft,
        false,
        move |mut menu, window, cx| {
            let log = report.console_log().to_path_buf();
            let handle = window.window_handle();
            let upload = report.clone();
            if report
                .analysis()
                .primary
                .as_ref()
                .and_then(|f| destination(&f.actions))
                .is_some()
            {
                let retry = retry.clone();
                menu = menu.item(
                    QuietMenuItem::new(tr(cx, "crash.retry"))
                        .icon(DesignIcon::RotateCcw)
                        .on_click(move |window, cx| retry(Action::Retry, window, cx)),
                );
            }
            menu.item(
                QuietMenuItem::new(tr(cx, "crash.open-log"))
                    .icon(DesignIcon::FileText)
                    .on_click(move |_, cx| cx.open_with_system(&log)),
            )
            .separator()
            .item(
                QuietMenuItem::new(tr(cx, "crash.upload"))
                    .icon(DesignIcon::Upload)
                    .on_click(move |_, cx| start_upload(upload.clone(), handle, cx)),
            )
            .item(
                QuietMenuItem::new(tr(cx, "log-share.history"))
                    .icon(DesignIcon::History)
                    .on_click(share::open_history),
            )
        },
    )
}

fn start_upload(report: Arc<RunReport>, handle: axlauncher_ui::AnyWindowHandle, cx: &mut App) {
    let runtime = super::log_share_runtime(cx);
    let task = cx.background_spawn(async move {
        axlauncher_core::desktop::log_share::prepare(&runtime, &report)
    });
    cx.spawn(async move |cx| {
        let result = task.await;
        if let Err(error) = cx.update_window(handle, move |_, window, cx| {
            show_upload_preview(result, window, cx)
        }) {
            tracing::debug!(%error, "crash dialog window closed before upload preview arrived");
        }
    })
    .detach();
}

fn show_upload_preview(
    result: Result<axlauncher_core::desktop::log_share::UploadPreview, String>,
    window: &mut Window,
    cx: &mut App,
) {
    match result {
        Ok(preview) => share::open_preview(preview, window, cx),
        Err(error) => window.push_notification(quiet_toast(NotificationType::Error, error, cx), cx),
    }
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
