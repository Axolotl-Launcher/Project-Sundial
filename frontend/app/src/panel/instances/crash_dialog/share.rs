// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

mod preview;
mod qr;
pub(super) use preview::{prepare_bundle, send_mclogs};

use axlauncher_core::desktop::DesktopRuntime;
use axlauncher_core::desktop::log_share::{self, Failure, LogShareError, Provider, UploadRecord};
use axlauncher_ui::{
    App, AppContext, Button, ClipboardItem, DialogFooter, Div, ElementId, InteractiveElement,
    IntoElement, Label, NotificationType, ParentElement, ScrollableElement, Skeleton, Styled,
    SurfaceLevels, Window, WindowExt, open_quiet_dialog, quiet_toast, secondary_button, v_flex,
};
use axlauncher_ui::{ConfirmationKind, QuietDialog, RenderImage, img, open_quiet_confirmation, px};

use crate::i18n::{interpolate, tr};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deletion {
    Idle,
    Pending,
    Deleted,
}

struct Receipt {
    record: UploadRecord,
    deletion: Rc<Cell<Deletion>>,
    code: Option<std::sync::Arc<RenderImage>>,
}

impl Receipt {
    fn new(record: UploadRecord) -> Self {
        Self {
            code: qr::render(record.url()),
            record,
            deletion: Rc::new(Cell::new(Deletion::Idle)),
        }
    }

    fn show(&self, dialog: QuietDialog, window: &Window, cx: &App) -> QuietDialog {
        let Self {
            record,
            deletion,
            code,
        } = self;
        let url = record.url().to_owned();
        let copy = url.clone();
        let open = url.clone();
        let current = log_share::record(record);
        let deleted = deletion.get() == Deletion::Deleted || current.is_none();
        let busy = deletion.get() == Deletion::Pending;
        let record = current.as_ref().unwrap_or(record);
        let body = v_flex()
            .gap_2()
            .children((!deleted).then(|| {
                v_flex()
                    .items_center()
                    .gap_2()
                    .children(code.clone().map(|image| img(image).size(px(148.))))
                    .child(Label::new(url).id("log-share-upload-url").selectable(true))
            }))
            .children(
                (!deleted && record.provider() == Provider::LogShare)
                    .then(|| analysis_controls(record, busy, cx)),
            )
            .children((!deleted && !record.is_deletable()).then(|| {
                Label::new(tr(cx, "crash.delete-unavailable")).id("log-share-delete-unavailable")
            }))
            .children(deleted.then(|| Label::new(tr(cx, "crash.deleted")).id("log-share-deleted")));
        let footer = DialogFooter::new()
            .child(
                secondary_button("crash-copy-link", deleted, cx)
                    .label(tr(cx, "crash.copy-link"))
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                        window.push_notification(
                            quiet_toast(NotificationType::Info, tr(cx, "log-share.copied"), cx),
                            cx,
                        );
                    }),
            )
            .child(
                secondary_button("crash-open-link", deleted, cx)
                    .label(tr(cx, "crash.open-link"))
                    .on_click(move |_, _, cx| cx.open_url(&open)),
            )
            .child(delete_button(record, deletion, deleted, cx));
        dialog
            .title(tr(cx, "crash.uploaded-title"))
            .child(scroll_content("share-receipt", body, window))
            .footer(footer)
    }
}

fn scroll_content(id: &'static str, body: Div, window: &Window) -> impl IntoElement + use<> {
    let height = (window.viewport_size().height - px(220.)).clamp(px(96.), px(400.));
    body.id(id).overflow_y_scrollbar().py_1().max_h(height)
}

fn open_result(record: UploadRecord, window: &mut Window, cx: &mut App) {
    let receipt = Receipt::new(record);
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        receipt.show(dialog, window, cx)
    });
}

pub(super) fn open_history(window: &mut Window, cx: &mut App) {
    open_quiet_dialog(window, cx, |dialog, window, cx| {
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
        let body = v_flex()
            .gap_2()
            .children(empty.then(|| Label::new(tr(cx, "log-share.history-empty"))))
            .children(rows);
        dialog
            .title(tr(cx, "log-share.history"))
            .child(scroll_content("share-history", body, window))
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

fn insight_button(record: &UploadRecord, file: &str, busy: bool, cx: &App) -> Button {
    let record = record.clone();
    let file = file.to_owned();
    let label = if file.is_empty() {
        tr(cx, "log-share.view-insights").to_owned()
    } else {
        file.clone()
    };
    secondary_button(ElementId::Name(format!("insight:{file}").into()), busy, cx)
        .label(label)
        .on_click(move |_, window, cx| fetch_insights(record.clone(), file.clone(), window, cx))
}

fn fetch_insights(record: UploadRecord, file: String, window: &mut Window, cx: &mut App) {
    let result = Rc::new(OnceCell::new());
    let target = Rc::downgrade(&result);
    show_insights(file.clone(), result, window, cx);
    run_request(
        window,
        cx,
        move |runtime| log_share::insights(runtime, &record, &file),
        move |response, window, _| {
            if let Some(result) = target.upgrade() {
                result.get_or_init(|| response.map(|insights| insights.to_string()));
                window.refresh();
            }
        },
    );
}

fn show_insights(
    file: String,
    result: Rc<OnceCell<Result<String, String>>>,
    window: &mut Window,
    cx: &mut App,
) {
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let title = if file.is_empty() {
            tr(cx, "log-share.online-analysis").to_owned()
        } else {
            interpolate(tr(cx, "log-share.insights-title"), &[("file", &file)])
        };
        let body = v_flex().gap_2();
        let body = match result.get() {
            None => body
                .child(Label::new(tr(cx, "log-share.analyzing")))
                .child(Skeleton::new().w_full().h(px(48.))),
            Some(Ok(text)) => body.child(Label::new(text.clone()).selectable(true)),
            Some(Err(error)) => body.child(
                Label::new(error.clone()).text_color(SurfaceLevels::current(cx).danger_text),
            ),
        };
        dialog
            .title(title)
            .child(scroll_content("share-insights", body, window))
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
    .on_click(move |_, window, cx| {
        let record = target.clone();
        let deletion = deletion.clone();
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Destructive,
            tr(cx, "log-share.delete-title"),
            interpolate(
                tr(cx, "log-share.delete-description"),
                &[("url", record.url())],
            ),
            (tr(cx, "crash.cancel"), tr(cx, "crash.delete-upload")),
            move |window, cx| delete_upload(record.clone(), &deletion, window, cx),
        );
    })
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
    let (kind, message) = match result {
        Ok(()) => (NotificationType::Info, tr(cx, "crash.deleted").to_owned()),
        Err(error) => (NotificationType::Error, error),
    };
    window.push_notification(quiet_toast(kind, message, cx), cx);
}

fn failure_message(error: Failure, cx: &App) -> String {
    let key = match error {
        Failure::Local(message) => return message,
        Failure::MissingLog => "log-share.missing",
        Failure::NoToken => "crash.delete-unavailable",
        Failure::Unconfirmed => "log-share.delete-unconfirmed",
        Failure::McLogsLimit => "log-share.mclogs-limit",
        Failure::Service(error) => match error {
            LogShareError::Transport => "log-share.connection",
            LogShareError::RateLimited {
                retry_after: Some(seconds),
            } if seconds > 0 => {
                return interpolate(
                    tr(cx, "log-share.retry-after"),
                    &[("seconds", &seconds.to_string())],
                );
            }
            LogShareError::RateLimited { .. } => "log-share.rate-limited",
            LogShareError::Unavailable(code) | LogShareError::Rejected { code, .. } => {
                return interpolate(
                    tr(cx, "log-share.request-failed"),
                    &[("code", &code.to_string())],
                );
            }
            LogShareError::InvalidResponse => "log-share.invalid-response",
            LogShareError::TooLarge => "log-share.limit",
            LogShareError::InvalidRequest => "log-share.invalid-log",
        },
    };
    tr(cx, key).to_owned()
}

fn run_request<T: Send + 'static>(
    window: &Window,
    cx: &App,
    request: impl FnOnce(&DesktopRuntime) -> Result<T, Failure> + Send + 'static,
    completed: impl FnOnce(Result<T, String>, &mut Window, &mut App) + 'static,
) {
    let runtime = super::log_share_runtime(cx);
    let work = cx.background_spawn(async move { request(&runtime) });
    window
        .spawn(cx, async move |cx| {
            let result = work.await;
            if let Err(error) = cx.update(|window, cx| {
                let result = result.map_err(|error| failure_message(error, cx));
                completed(result, window, cx);
            }) {
                tracing::debug!(%error, "Window closed before the LogShare request finished");
            }
        })
        .detach();
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/share.rs"]
mod tests;
