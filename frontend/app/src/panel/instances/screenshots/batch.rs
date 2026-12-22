// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Freeze selections before opening an OS picker or a confirmation dialog.
use super::{RootView, Screenshot, Screenshots};
use crate::{
    i18n::{interpolate, tr},
    panel::shell::Page,
};
use axlauncher_core::desktop::{
    bootstrap::DataRoot, events::DesktopEvents, instance_queries::screenshots::export,
    modpacks::default_export_directory,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, AsyncWindowContext, ConfirmationKind, Context, DesignIcon, Disableable, Div,
    NotificationType, WeakEntity, Window, WindowExt, h_flex,
    library::{Tone, button},
    open_quiet_confirmation, quiet_toast,
};
use std::sync::Arc;

enum Outcome {
    Cancelled,
    Exported,
    ExportFailed,
    Recycled { total: usize, failed: usize },
}

impl Screenshots {
    pub(in crate::panel) fn busy(&self) -> bool {
        self.busy
    }

    pub(super) fn batch_tools(&self, cx: &Context<'_, RootView>) -> Div {
        let busy = self.busy || self.loading.is_some();
        let export = button("screenshots-export", Tone::Normal, cx)
            .debug_selector(|| "screenshots-export".into())
            .icon(DesignIcon::Archive)
            .label(tr(cx, "screenshots.export"))
            .disabled(busy)
            .on_click(cx.listener(|view, _, window, cx| view.export_screenshots(window, cx)));
        let delete = button("screenshots-delete", Tone::Plain, cx)
            .debug_selector(|| "screenshots-delete".into())
            .icon(DesignIcon::Trash)
            .accessibility_label(tr(cx, "screenshots.recycle"))
            .tooltip(tr(cx, "screenshots.recycle"))
            .disabled(busy)
            .on_click(cx.listener(|view, _, window, cx| {
                let shots = view.screenshots.selected();
                confirm_recycle(shots, cx.weak_entity(), window, cx);
            }));
        h_flex().gap_2().child(export).child(delete)
    }
}

impl RootView {
    fn export_screenshots(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let shots = self.screenshots.selected();
        if shots.is_empty() || self.screenshots.busy {
            return;
        }
        let Some(start) = default_export_directory() else {
            report(Outcome::ExportFailed, window, cx);
            return;
        };
        let picker = cx.prompt_for_new_path(&start, Some("Screenshots.zip"));
        let events = self.events.clone();
        self.screenshots.busy = true;
        self.screenshots.selection.exported = false;
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let destination = picker.await.ok().and_then(Result::ok);
            let outcome = save_zip(&events, shots, destination).await;
            finish(view, outcome, cx);
        })
        .detach();
    }

    fn recycle_screenshots(
        &mut self,
        shots: Arc<[Screenshot]>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if shots.is_empty() || self.screenshots.busy {
            return;
        }
        let Some(data) = self.paths.clone() else {
            report(
                Outcome::Recycled {
                    total: shots.len(),
                    failed: shots.len(),
                },
                window,
                cx,
            );
            return;
        };
        self.screenshots.busy = true;
        let events = self.events.clone();
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let outcome = recycle(&events, data, &shots).await;
            finish(view, outcome, cx);
        })
        .detach();
    }
}

async fn save_zip(
    events: &DesktopEvents,
    shots: Vec<Screenshot>,
    destination: Option<Option<std::path::PathBuf>>,
) -> Outcome {
    let path = match destination {
        Some(Some(path)) => path,
        Some(None) => return Outcome::Cancelled,
        None => return Outcome::ExportFailed,
    };
    match export(events, shots, path).await {
        Ok(()) => Outcome::Exported,
        Err(error) => {
            tracing::warn!(%error, "Could not export screenshots");
            Outcome::ExportFailed
        }
    }
}

async fn recycle(events: &DesktopEvents, data: DataRoot, shots: &[Screenshot]) -> Outcome {
    let mut failed = 0;
    // Await each writer settlement before submitting more work to the instance lane.
    for shot in shots {
        if let Err(error) = shot.recycle(events, data.clone()).await {
            tracing::warn!(%error, "Could not recycle screenshot");
            failed += 1;
        }
    }
    Outcome::Recycled {
        total: shots.len(),
        failed,
    }
}

pub(super) fn confirm_recycle(
    shots: Vec<Screenshot>,
    view: WeakEntity<RootView>,
    window: &mut Window,
    cx: &mut App,
) {
    if shots.is_empty() {
        return;
    }
    let shots: Arc<[Screenshot]> = shots.into();
    let text = interpolate(
        tr(cx, "screenshots.confirm"),
        &[("count", &shots.len().to_string())],
    );
    let title = tr(cx, "screenshots.recycle");
    open_quiet_confirmation(
        window,
        cx,
        ConfirmationKind::Destructive,
        title,
        text,
        (tr(cx, "content-index.cancel"), title),
        move |window, cx| {
            view.update(cx, |view, cx| {
                view.recycle_screenshots(shots.clone(), window, cx)
            })
            .unwrap_or_else(|error| tracing::debug!(%error, "Gallery closed"));
        },
    );
}

fn finish(view: WeakEntity<RootView>, outcome: Outcome, cx: &mut AsyncWindowContext) {
    view.update_in(cx, |view, window, cx| {
        view.screenshots.busy = false;
        if matches!(outcome, Outcome::Recycled { .. }) && view.page == Page::Screenshots {
            view.refresh_screenshots(cx);
        }
        if matches!(outcome, Outcome::Exported) && view.screenshots.selection.active() {
            view.screenshots.selection.exported = true;
        } else {
            report(outcome, window, cx);
        }
        cx.notify();
    })
    .unwrap_or_else(|error| tracing::debug!(%error, "Gallery closed before batch finished"));
}

fn report(outcome: Outcome, window: &mut Window, cx: &mut App) {
    let (kind, message) = match outcome {
        Outcome::Cancelled => return,
        Outcome::Exported => (
            NotificationType::Success,
            tr(cx, "screenshots.exported").to_owned(),
        ),
        Outcome::ExportFailed => (
            NotificationType::Error,
            tr(cx, "screenshots.export-failed").to_owned(),
        ),
        Outcome::Recycled { failed: 0, total } => (
            NotificationType::Success,
            interpolate(
                tr(cx, "screenshots.recycled"),
                &[("count", &total.to_string())],
            ),
        ),
        Outcome::Recycled { total, failed } => (
            NotificationType::Error,
            interpolate(
                tr(cx, "screenshots.recycle-failed"),
                &[
                    ("failed", &failed.to_string()),
                    ("total", &total.to_string()),
                ],
            ),
        ),
    };
    window.push_notification(quiet_toast(kind, message, cx), cx);
}
