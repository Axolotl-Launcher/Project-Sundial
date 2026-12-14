// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Catalog transfers continue in the download center after their chooser closes.

use std::path::PathBuf;

use super::Discover;
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::content_catalog::{
    CatalogDownloadError, SaveReport, VersionFile,
};
use axlauncher_ui::{App, AppContext, Context, NotificationType, Window, WindowExt, quiet_toast};

pub(super) enum Saved {
    File(PathBuf),
    Bundle(SaveReport),
}

pub(super) type Outcome = Result<Saved, CatalogDownloadError>;

impl Discover {
    pub(super) fn save_file(
        &mut self,
        file: VersionFile,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(paths) = &self.paths else { return };
        if self.choosing_file || !file.download_available() {
            return;
        }
        let selection = cx.prompt_for_new_path(paths.identity(), file.suggested_name());
        self.choosing_file = true;
        cx.notify();
        let chooser = async move {
            selection
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result.map_err(|error| error.to_string()))
        };
        choose(chooser, window, cx, move |view, answer, window, cx| {
            view.save_selection(answer, file, window, cx);
        });
    }

    fn save_selection(
        &mut self,
        answer: Result<Option<PathBuf>, String>,
        file: VersionFile,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.choosing_file = false;
        cx.notify();
        match answer {
            Ok(Some(path)) => {
                let center = self.events.download_center();
                submit(
                    move || file.download(&center, &path).map(|()| Saved::File(path)),
                    window,
                    cx,
                );
            }
            Ok(None) => (),
            Err(error) => failed(&error, window, cx),
        }
    }
}

pub(super) fn choose<V: 'static, T: 'static>(
    chooser: impl Future<Output = Result<Option<T>, String>> + 'static,
    window: &mut Window,
    cx: &mut Context<'_, V>,
    accept: impl FnOnce(&mut V, Result<Option<T>, String>, &mut Window, &mut Context<'_, V>) + 'static,
) {
    cx.spawn_in(window, async move |view, cx| {
        let answer = chooser.await;
        view.update_in(cx, |view, window, cx| accept(view, answer, window, cx))
            .unwrap_or_else(|error| tracing::debug!(%error, "view closed while choosing a path"));
    })
    .detach();
}

pub(super) fn submit(
    save: impl FnOnce() -> Outcome + Send + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let task = cx.background_spawn(async move { save() });
    window.push_notification(
        quiet_toast(
            NotificationType::Info,
            tr(cx, "discover.download-queued"),
            cx,
        ),
        cx,
    );
    window
        .spawn(cx, async move |cx| {
            let outcome = task.await;
            if let Err(error) = cx.update(|window, cx| finish(outcome, window, cx)) {
                tracing::debug!(%error, "download feedback window closed");
            }
        })
        .detach();
}

fn finish(outcome: Outcome, window: &mut Window, cx: &mut App) {
    let (kind, text) = match outcome {
        Ok(Saved::File(path)) => (
            NotificationType::Success,
            interpolate(
                tr(cx, "discover.saved-file"),
                &[("path", &path.to_string_lossy())],
            ),
        ),
        Ok(Saved::Bundle(report)) => {
            let kind = if report.is_complete() {
                NotificationType::Success
            } else {
                NotificationType::Warning
            };
            (kind, report_text(&report, cx))
        }
        Err(CatalogDownloadError::Cancelled) => return,
        Err(error) => return failed(&error.to_string(), window, cx),
    };
    window.push_notification(quiet_toast(kind, text, cx), cx);
}

pub(super) fn failed(error: &str, window: &mut Window, cx: &mut App) {
    let message = interpolate(tr(cx, "discover.download-failed"), &[("error", error)]);
    window.push_notification(quiet_toast(NotificationType::Error, message, cx), cx);
}

/// What a multi-file save did, naming any file that failed.
fn report_text(report: &SaveReport, cx: &App) -> String {
    let failed: Vec<_> = report.unsaved().map(|file| file.name.as_str()).collect();
    if !failed.is_empty() {
        return interpolate(
            tr(cx, "discover.download-dialog.partial"),
            &[
                ("count", &failed.len().to_string()),
                ("names", &failed.join(tr(cx, "discover.list-separator"))),
            ],
        );
    }
    match &report.archive {
        Some(path) => interpolate(
            tr(cx, "discover.saved-file"),
            &[("path", &path.to_string_lossy())],
        ),
        None => interpolate(
            tr(cx, "discover.download-dialog.saved"),
            &[("count", &report.files.len().to_string())],
        ),
    }
}
