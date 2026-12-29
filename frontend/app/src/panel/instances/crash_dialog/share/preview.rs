// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::logs::{Reader, shortcuts};
use super::{Receipt, interpolate, run_request, scroll_content, tr};
use axlauncher_core::desktop::{
    DesktopRuntime,
    diagnostics::{LogPreview, RunReport},
    log_share::{self, Provider, UploadPreview},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Button, DesignIcon, DialogFooter, Disableable, Label, NotificationType, QuietDialog,
    Skeleton, SurfaceLevels, Window, WindowExt, compact_secondary_button, open_quiet_dialog,
    primary_button, px, quiet_toast, secondary_button, v_flex,
};
use std::{cell::RefCell, rc::Rc, sync::Arc};

enum Stage {
    Preparing,
    Ready(UploadPreview),
    Sending,
    Sent(Receipt),
    Failed(String),
}

type Request = Rc<RefCell<Stage>>;

pub(in super::super) fn mclogs_button(log: Option<Arc<LogPreview>>, cx: &App) -> Button {
    compact_secondary_button("crash-mclogs", false, cx)
        .label(tr(cx, "log-share.mclogs"))
        .disabled(log.is_none())
        .on_click(move |_, window, cx| {
            if let Some(log) = log.clone() {
                prepare(window, cx, move |_| log_share::prepare_mclogs(&log));
            }
        })
}

pub(in super::super) fn prepare_bundle(report: Arc<RunReport>, window: &mut Window, cx: &mut App) {
    prepare(window, cx, move |runtime| {
        log_share::prepare(runtime, &report)
    });
}

fn prepare(
    window: &mut Window,
    cx: &mut App,
    request: impl FnOnce(&DesktopRuntime) -> Result<UploadPreview, log_share::Failure> + Send + 'static,
) {
    let state = Rc::new(RefCell::new(Stage::Preparing));
    let target = Rc::downgrade(&state);
    show(state, window, cx);
    run_request(window, cx, request, move |result, window, _| {
        if let Some(state) = target.upgrade() {
            *state.borrow_mut() = result.map_or_else(Stage::Failed, Stage::Ready);
            window.refresh();
        }
    });
}

fn show(state: Request, window: &mut Window, cx: &mut App) {
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let width = (window.viewport_size().width - px(40.)).min(px(520.));
        let dialog = dialog.width(width).on_ok(|_, _, _| false);
        let title = tr(cx, "crash.upload-title");
        match &*state.borrow() {
            Stage::Preparing => dialog
                .title(title)
                .child(Label::new(tr(cx, "log-share.preparing")))
                .child(Skeleton::new().w_full().h(px(60.))),
            Stage::Ready(preview) => review(dialog.title(title), preview, &state, window, cx),
            Stage::Sending => dialog
                .title(tr(cx, "log-share.sending"))
                .child(Label::new(tr(cx, "log-share.sending-hint")))
                .child(Skeleton::new().w_full().h(px(36.))),
            Stage::Sent(receipt) => receipt.show(dialog, window, cx),
            Stage::Failed(error) => dialog.title(tr(cx, "log-share.failed")).child(
                Label::new(error.clone()).text_color(SurfaceLevels::current(cx).danger_text),
            ),
        }
    });
}

fn review(
    dialog: QuietDialog,
    preview: &UploadPreview,
    state: &Request,
    window: &Window,
    cx: &App,
) -> QuietDialog {
    let consent = match preview.provider() {
        Provider::McLogs => "log-share.mclogs-consent",
        Provider::LogShare => "log-share.consent",
    };
    let files = preview.files().enumerate().map(|(i, (name, bytes))| {
        let name = name.to_owned();
        let state = state.clone();
        let label = interpolate(
            tr(cx, "log-share.file-size"),
            &[
                ("name", &name),
                ("size", &crate::byte_size::byte_size(bytes as u64)),
            ],
        );
        compact_secondary_button(("review-log", i), false, cx)
            .icon(DesignIcon::FileText)
            .label(label)
            .tooltip(tr(cx, "log-share.inspect"))
            .on_click(move |_, window, cx| inspect(&state, &name, window, cx))
    });
    let body = v_flex()
        .gap_2()
        .child(Label::new(tr(cx, consent)).id("log-share-consent"))
        .children(files)
        .child(
            Label::new(preview_details(preview, cx))
                .id("log-share-preview")
                .text_sm(),
        );
    let state = state.clone();
    let footer = DialogFooter::new()
        .child(
            secondary_button("crash-upload-cancel", false, cx)
                .label(tr(cx, "crash.cancel"))
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
        .child(
            primary_button("crash-upload-confirm", false, cx)
                .label(tr(cx, "crash.upload-confirm"))
                .on_click(move |_, window, cx| confirm(&state, window, cx)),
        );
    dialog
        .child(scroll_content("share-consent", body, window))
        .footer(footer)
}

fn inspect(state: &Request, name: &str, window: &mut Window, cx: &mut App) {
    let Stage::Ready(preview) = &*state.borrow() else {
        return;
    };
    let Some(content) = preview.content(name) else {
        return;
    };
    let reader = cx.new(|cx| Reader::preview(name, content.to_owned(), window, cx));
    let focus = cx.focus_handle();
    let initial = focus.clone();
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let size = window.viewport_size();
        let body = v_flex()
            .h((size.height - px(190.)).clamp(px(180.), px(540.)))
            .child(reader.clone());
        dialog
            .title(tr(cx, "log-share.inspect"))
            .width((size.width - px(48.)).min(px(760.)))
            .on_ok(|_, _, _| false)
            .child(shortcuts(body, reader.clone(), None, &focus))
    });
    initial.focus(window, cx);
}

fn preview_details(preview: &UploadPreview, cx: &App) -> String {
    let counts = preview.counts();
    let mut lines = Vec::new();
    for (key, files) in [
        ("log-share.shortened", preview.shortened()),
        ("log-share.omitted", preview.omitted()),
    ] {
        if !files.is_empty() {
            lines.push(interpolate(
                tr(cx, key),
                &[("files", &<[_]>::join(files, ", "))],
            ));
        }
    }
    let redactions = [
        ("crash.redact.tokens", counts.tokens),
        ("crash.redact.paths", counts.user_paths),
        ("crash.redact.ips", counts.ips),
        ("crash.redact.player", counts.player),
    ];
    if redactions.iter().any(|(_, count)| *count > 0) {
        lines.push(tr(cx, "log-share.redactions").to_owned());
        lines.extend(
            redactions
                .into_iter()
                .filter(|(_, count)| *count > 0)
                .map(|(key, count)| format!("{} · {count}", tr(cx, key))),
        );
    } else {
        lines.push(tr(cx, "log-share.no-redactions").to_owned());
    }
    if preview.provider() == Provider::LogShare {
        append_metadata(&mut lines, preview, cx);
    }
    <[_]>::join(&lines, "\n")
}

fn append_metadata(lines: &mut Vec<String>, preview: &UploadPreview, cx: &App) {
    lines.push(String::new());
    lines.push(tr(cx, "log-share.public-metadata").to_owned());
    lines.extend(preview.metadata().map(|(key, value)| {
        let label = match key {
            "launcher" => tr(cx, "log-share.metadata-launcher"),
            "minecraft" => tr(cx, "log-share.metadata-minecraft"),
            "os" => tr(cx, "log-share.metadata-os"),
            "findings" => tr(cx, "log-share.metadata-findings"),
            _ => key,
        };
        format!("{label} · {value}")
    }));
    let source_label = tr(cx, "log-share.metadata-source");
    let source = preview.source();
    lines.extend(std::iter::once(format!("{source_label} · {source}")));
}

fn confirm(state: &Request, window: &mut Window, cx: &mut App) {
    if !matches!(*state.borrow(), Stage::Ready(_)) {
        return;
    }
    let Stage::Ready(preview) = state.replace(Stage::Sending) else {
        return;
    };
    window.refresh();
    let target = Rc::downgrade(state);
    run_request(
        window,
        cx,
        move |runtime| log_share::upload(runtime, preview),
        move |result, window, cx| {
            if let Some(state) = target.upgrade() {
                *state.borrow_mut() =
                    result.map_or_else(Stage::Failed, |record| Stage::Sent(Receipt::new(record)));
                window.refresh();
            } else {
                let (kind, message) = match result {
                    Ok(_) => (
                        NotificationType::Info,
                        tr(cx, "log-share.sent-background").to_owned(),
                    ),
                    Err(error) => (NotificationType::Error, error),
                };
                window.push_notification(quiet_toast(kind, message, cx), cx);
            }
        },
    );
}

#[cfg(test)]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/share/preview.rs"]
mod tests;
