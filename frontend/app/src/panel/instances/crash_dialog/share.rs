// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

mod qr;

use axlauncher_core::desktop::log_share::{self, Provider, UploadPreview, UploadRecord};
use axlauncher_core::desktop::{DesktopRuntime, diagnostics::RunReport};
use axlauncher_ui::{
    App, AppContext, Button, ClipboardItem, DialogFooter, ElementId, Label, NotificationType,
    ParentElement, ScrollableElement, Styled, Window, WindowExt, open_quiet_dialog, primary_button,
    quiet_toast, secondary_button, v_flex,
};
use axlauncher_ui::{compact_secondary_button, img, px};

use crate::i18n::{interpolate, tr};

pub(super) fn mclogs_button(report: std::sync::Arc<RunReport>, file: String, cx: &App) -> Button {
    compact_secondary_button("crash-mclogs", false, cx)
        .label(tr(cx, "log-share.mclogs"))
        .on_click(move |_, window, cx| {
            let report = report.clone();
            let file = file.clone();
            run_request(
                window,
                cx,
                move |_| log_share::prepare_mclogs(&report, &file),
                |result, window, cx| finish_request(result, open_preview, window, cx),
            );
        })
}

pub(super) fn open_preview(preview: UploadPreview, window: &mut Window, cx: &mut App) {
    let consent_key = match preview.provider() {
        Provider::McLogs => "log-share.mclogs-consent",
        Provider::LogShare => "log-share.consent",
    };
    let preview = Rc::new(RefCell::new(Some(preview)));
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let details = preview
            .borrow()
            .as_ref()
            .map(|preview| preview_details(preview, cx));
        let consent = Rc::clone(&preview);
        let footer = DialogFooter::new()
            .child(
                secondary_button("crash-upload-cancel", false, cx)
                    .label(tr(cx, "crash.cancel"))
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                primary_button("crash-upload-confirm", details.is_none(), cx)
                    .label(tr(cx, "crash.upload-confirm"))
                    .on_click(move |_, window, cx| confirm_upload(&consent, window, cx)),
            );
        dialog
            .title(tr(cx, "crash.upload-title"))
            .child(
                v_flex()
                    .gap_2()
                    .child(Label::new(tr(cx, consent_key)).id("log-share-consent"))
                    .children(details.map(|details| Label::new(details).id("log-share-preview")))
                    .overflow_y_scrollbar()
                    .max_h_96(),
            )
            .footer(footer)
    });
}

fn preview_details(preview: &UploadPreview, cx: &App) -> String {
    let mut lines = preview
        .files()
        .map(|(name, bytes)| {
            interpolate(
                tr(cx, "log-share.file-size"),
                &[("name", name), ("bytes", &bytes.to_string())],
            )
        })
        .collect::<Vec<_>>();
    if preview.provider() == Provider::LogShare {
        append_metadata(&mut lines, preview, cx);
    }
    let counts = preview.counts();
    lines.push(String::new());
    lines.extend(
        [
            ("crash.redact.tokens", counts.tokens),
            ("crash.redact.paths", counts.user_paths),
            ("crash.redact.ips", counts.ips),
            ("crash.redact.player", counts.player),
        ]
        .map(|(key, count)| format!("{} · {count}", tr(cx, key))),
    );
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

fn confirm_upload(preview: &RefCell<Option<UploadPreview>>, window: &mut Window, cx: &mut App) {
    let Some(preview) = preview.borrow_mut().take() else {
        return;
    };
    window.close_dialog(cx);
    run_request(
        window,
        cx,
        move |runtime| log_share::upload(runtime, preview),
        |result, window, cx| {
            finish_request(result, open_result, window, cx);
        },
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deletion {
    Idle,
    Pending,
    Deleted,
}

fn open_result(record: UploadRecord, window: &mut Window, cx: &mut App) {
    let deletion = Rc::new(Cell::new(Deletion::Idle));
    let code = qr::render(record.url());
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let url = record.url().to_owned();
        let copy = url.clone();
        let open = url.clone();
        let current = log_share::record(&record);
        let deleted = deletion.get() == Deletion::Deleted || current.is_none();
        let busy = deletion.get() == Deletion::Pending;
        let record = current.as_ref().unwrap_or(&record);
        let body = v_flex()
            .gap_2()
            .children((!deleted).then(|| {
                v_flex()
                    .items_center()
                    .gap_2()
                    .children(code.clone().map(|image| img(image).size(px(148.))))
                    .child(Label::new(url).id("log-share-upload-url"))
            }))
            .children(
                (!deleted && record.provider() == Provider::LogShare)
                    .then(|| analysis_controls(record, busy, cx)),
            )
            .children((!deleted && !record.is_deletable()).then(|| {
                Label::new(tr(cx, "crash.delete-unavailable")).id("log-share-delete-unavailable")
            }))
            .children(deleted.then(|| Label::new(tr(cx, "crash.deleted")).id("log-share-deleted")))
            .overflow_y_scrollbar()
            .py_1()
            .max_h_96();
        let footer = DialogFooter::new()
            .child(
                secondary_button("crash-copy-link", deleted, cx)
                    .label(tr(cx, "crash.copy-link"))
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                    }),
            )
            .child(
                secondary_button("crash-open-link", deleted, cx)
                    .label(tr(cx, "crash.open-link"))
                    .on_click(move |_, _, cx| cx.open_url(&open)),
            )
            .child(delete_button(record, &deletion, deleted, cx));
        dialog
            .title(tr(cx, "crash.uploaded-title"))
            .child(body)
            .footer(footer)
    });
}

pub(super) fn open_history(window: &mut Window, cx: &mut App) {
    open_quiet_dialog(window, cx, |dialog, _, cx| {
        let records = log_share::history();
        let empty = records.is_empty();
        let rows = records.into_iter().rev().map(|record| {
            secondary_button(
                ElementId::Name(format!("log-share:{}", record.url()).into()),
                false,
                cx,
            )
            .label(record.url().to_owned())
            .on_click(move |_, window, cx| open_result(record.clone(), window, cx))
        });
        dialog.title(tr(cx, "log-share.history")).child(
            v_flex()
                .gap_2()
                .children(empty.then(|| Label::new(tr(cx, "log-share.history-empty"))))
                .children(rows)
                .overflow_y_scrollbar()
                .py_1()
                .max_h_96(),
        )
    });
}

fn analysis_controls(record: &UploadRecord, busy: bool, cx: &App) -> axlauncher_ui::Div {
    let body = v_flex()
        .gap_2()
        .child(Label::new(tr(cx, "log-share.online-analysis")).id("log-share-analysis-label"));
    if !record.requires_file_selection() {
        return body.child(insight_button(record, "", busy, cx));
    }
    body.children(
        record
            .files()
            .iter()
            .map(|file| insight_button(record, &file.name, busy, cx)),
    )
}

fn insight_button(record: &UploadRecord, file: &str, deleted: bool, cx: &App) -> Button {
    let record = record.clone();
    let file = file.to_owned();
    let label = if file.is_empty() {
        tr(cx, "log-share.view-insights").to_owned()
    } else {
        file.clone()
    };
    secondary_button(
        ElementId::Name(format!("insight:{file}").into()),
        deleted,
        cx,
    )
    .label(label)
    .on_click(move |_, window, cx| fetch_insights(record.clone(), file.clone(), window, cx))
}

fn fetch_insights(record: UploadRecord, file: String, window: &Window, cx: &App) {
    run_request(
        window,
        cx,
        move |runtime| log_share::insights(runtime, &record, &file),
        |result, window, cx| finish_request(result, open_insights, window, cx),
    );
}

fn open_insights(insights: log_share::Insights, window: &mut Window, cx: &mut App) {
    let body = insights.to_string();
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        dialog.title(tr(cx, "log-share.online-analysis")).child(
            v_flex()
                .child(Label::new(body.clone()))
                .overflow_y_scrollbar()
                .max_h_96(),
        )
    });
}

fn delete_button(
    record: &UploadRecord,
    deletion: &Rc<Cell<Deletion>>,
    deleted: bool,
    cx: &App,
) -> Button {
    let state = deletion.get();
    let deletion = Rc::clone(deletion);
    let target = record.clone();
    let label = if state == Deletion::Pending {
        "log-share.deleting"
    } else {
        "crash.delete-upload"
    };
    secondary_button(
        "crash-delete-upload",
        deleted || !record.is_deletable() || state != Deletion::Idle,
        cx,
    )
    .label(tr(cx, label))
    .on_click(move |_, window, cx| delete_upload(target.clone(), &deletion, window, cx))
}

fn delete_upload(
    record: UploadRecord,
    deletion: &Rc<Cell<Deletion>>,
    window: &mut Window,
    cx: &mut App,
) {
    if deletion.get() != Deletion::Idle {
        return;
    }
    deletion.set(Deletion::Pending);
    window.refresh();
    let deletion = Rc::downgrade(deletion);
    run_request(
        window,
        cx,
        move |runtime| log_share::delete(runtime, &record),
        move |result, window, cx| {
            finish_deletion(&deletion, result, window, cx);
        },
    );
}

fn finish_deletion(
    deletion: &std::rc::Weak<Cell<Deletion>>,
    result: Result<(), String>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(deletion) = deletion.upgrade() {
        deletion.set(if result.is_ok() {
            Deletion::Deleted
        } else {
            Deletion::Idle
        });
    }
    window.refresh();
    finish_request(
        result,
        |(), window, cx| {
            window.push_notification(
                quiet_toast(NotificationType::Info, tr(cx, "crash.deleted"), cx),
                cx,
            );
        },
        window,
        cx,
    );
}

fn run_request<T: Send + 'static>(
    window: &Window,
    cx: &App,
    request: impl FnOnce(&DesktopRuntime) -> Result<T, String> + Send + 'static,
    completed: impl FnOnce(Result<T, String>, &mut Window, &mut App) + 'static,
) {
    let runtime = super::log_share_runtime(cx);
    let work = cx.background_spawn(async move { request(&runtime) });
    window
        .spawn(cx, async move |cx| {
            let result = work.await;
            if let Err(error) = cx.update(|window, cx| completed(result, window, cx)) {
                tracing::debug!(%error, "Window closed before the LogShare request finished");
            }
        })
        .detach();
}

fn finish_request<T>(
    result: Result<T, String>,
    completed: impl FnOnce(T, &mut Window, &mut App),
    window: &mut Window,
    cx: &mut App,
) {
    match result {
        Ok(result) => completed(result, window, cx),
        Err(error) => window.push_notification(quiet_toast(NotificationType::Error, error, cx), cx),
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/share.rs"]
mod tests;
