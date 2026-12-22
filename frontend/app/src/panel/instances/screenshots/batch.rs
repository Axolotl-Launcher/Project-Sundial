// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Freeze selections before opening an OS picker or a confirmation dialog.
use super::{Screenshot, Screenshots, selection::Selection};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::{
    bootstrap::DataRoot, events::DesktopEvents, instance_queries::screenshots::export,
    modpacks::default_export_directory,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, AsyncWindowContext, ConfirmationKind, Context, DesignIcon, Disableable, Div,
    NotificationType, WeakEntity, Window, WindowExt, div, h_flex,
    library::{Tone, button},
    open_quiet_confirmation, quiet_toast,
};
use std::sync::Arc;

enum Outcome {
    Cancelled,
    Exported,
    ExportFailed,
    PickerFailed,
    DestinationExists,
    Busy,
    Recycled { total: usize, failed: usize },
}

impl Screenshots {
    pub(in crate::panel) fn busy(&self) -> bool {
        self.busy
    }

    pub(super) fn selection_tools(&self, cx: &Context<'_, Screenshots>) -> Div {
        let count = self.selection.positions.len().to_string();
        let status = if self.selection.exported {
            div()
                .debug_selector(|| "screenshots.exported".into())
                .child(tr(cx, "screenshots.exported"))
        } else {
            div()
                .debug_selector(|| format!("screenshots-selected-{count}"))
                .child(interpolate(
                    tr(cx, "screenshots.selected"),
                    &[("count", &count)],
                ))
        };
        let all = button("screenshots-all", Tone::Normal, cx)
            .debug_selector(|| "screenshots-all".into())
            .label(tr(cx, "screenshots.select-all"))
            .on_click(cx.listener(|view, _, _, cx| {
                view.select_all_visible();
                cx.notify();
            }));
        let clear = button("screenshots-clear", Tone::Plain, cx)
            .debug_selector(|| "screenshots-clear".into())
            .label(tr(cx, "screenshots.clear"))
            .on_click(cx.listener(|view, _, _, cx| {
                view.selection = Selection::default();
                cx.notify();
            }));
        h_flex()
            .w_full()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .py_2()
            .child(status.min_w_0().truncate().text_sm())
            .child(div().flex_1())
            .child(all)
            .child(clear)
            .child(self.membership_menu(cx))
            .child(self.batch_tools(cx))
    }

    fn batch_tools(&self, cx: &Context<'_, Screenshots>) -> Div {
        let busy = self.batch_blocked();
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
                let shots = view.selected();
                Self::confirm_recycle(shots, cx.weak_entity(), window, cx);
            }));
        h_flex().gap_2().child(export).child(delete)
    }
}

impl Screenshots {
    pub(super) fn batch_blocked(&self) -> bool {
        self.busy || self.loading.is_some()
    }

    pub(super) fn reject_busy(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.batch_blocked() {
            report(Outcome::Busy, window, cx);
            return true;
        }
        false
    }

    fn export_screenshots(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let shots = self.selected();
        if shots.is_empty() || self.reject_busy(window, cx) {
            return;
        }
        let Some(start) = default_export_directory() else {
            report(Outcome::ExportFailed, window, cx);
            return;
        };
        let name = jiff::tz::TimeZone::system()
            .to_datetime(jiff::Timestamp::now())
            .strftime("Screenshots-%Y-%m-%d_%H-%M-%S-%3f.zip")
            .to_string();
        let picker = cx.prompt_for_new_path(&start, Some(&name));
        let events = self.events.clone();
        self.busy = true;
        self.selection.exported = false;
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let outcome = match picker.await {
                Ok(Ok(Some(path))) => save_zip(&events, shots, path).await,
                Ok(Ok(None)) | Err(_) => Outcome::Cancelled,
                Ok(Err(error)) => picker_failed(error),
            };
            Self::finish(view, outcome, cx);
        })
        .detach();
    }

    fn recycle_screenshots(
        &mut self,
        shots: Arc<[Screenshot]>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if shots.is_empty() || self.reject_busy(window, cx) {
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
        self.busy = true;
        let events = self.events.clone();
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let outcome = recycle(&events, data, &shots).await;
            Self::finish(view, outcome, cx);
        })
        .detach();
    }
}

fn picker_failed(error: impl std::fmt::Display) -> Outcome {
    tracing::warn!(%error, "Could not open the screenshot export picker");
    Outcome::PickerFailed
}

async fn save_zip(
    events: &DesktopEvents,
    shots: Vec<Screenshot>,
    path: std::path::PathBuf,
) -> Outcome {
    match export(events, shots, path).await {
        Ok(()) => Outcome::Exported,
        Err(axlauncher_core::desktop::instances::InstanceCommandError::DestinationExists) => {
            Outcome::DestinationExists
        }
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

impl Screenshots {
    pub(super) fn confirm_recycle(
        shots: Vec<Screenshot>,
        view: WeakEntity<Screenshots>,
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
                let files = shots.clone();
                view.update(cx, |g, cx| g.recycle_screenshots(files, window, cx))
                    .unwrap_or_else(|error| tracing::debug!(%error, "Gallery closed"));
            },
        );
    }

    fn finish_batch(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.busy = false;
        if matches!(outcome, Outcome::Recycled { .. }) && !self.instances.is_empty() {
            self.refresh_screenshots(cx);
        }
        if matches!(outcome, Outcome::Exported) && self.selection.active() {
            self.selection.exported = true;
        } else {
            report(outcome, window, cx);
        }
        cx.notify();
    }

    fn finish(view: WeakEntity<Screenshots>, outcome: Outcome, cx: &mut AsyncWindowContext) {
        view.update_in(cx, |view, window, cx| {
            view.finish_batch(outcome, window, cx);
        })
        .unwrap_or_else(|error| tracing::debug!(%error, "Gallery closed before batch finished"));
    }
}

fn report(outcome: Outcome, window: &mut Window, cx: &mut App) {
    let (kind, message) = match outcome {
        Outcome::Cancelled => return,
        Outcome::Exported => (
            NotificationType::Success,
            tr(cx, "screenshots.exported").to_owned(),
        ),
        Outcome::Busy => (
            NotificationType::Error,
            tr(cx, "screenshots.busy").to_owned(),
        ),
        Outcome::PickerFailed => (
            NotificationType::Error,
            tr(cx, "screenshots.picker-failed").to_owned(),
        ),
        Outcome::DestinationExists => (
            NotificationType::Error,
            tr(cx, "screenshots.export-exists").to_owned(),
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
