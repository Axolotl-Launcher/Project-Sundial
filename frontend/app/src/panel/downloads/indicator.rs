// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{TaskId, TaskSnapshot, TaskState};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Context, DesignIcon, Disableable as _, DismissEvent,
    Entity, EventEmitter, FocusHandle, Focusable, IntoElement, NavigationFrame, ProgressState,
    Render, Window, div, h_flex, library, px, quiet_progress, quiet_view_popover,
    title_count_badge, title_download_active, title_download_idle, title_popup, title_popup_detail,
    title_popup_detail_line, title_popup_empty, title_popup_footer, title_popup_header,
    title_popup_row, title_popup_row_name,
};

use super::summary::{active_stage, byte_label, phase_key, speed_label, task_percent};
use super::task_card::task_status;
use super::{DownloadsPanel, received};
use crate::i18n::{interpolate, tr};

const POPUP_WIDTH: axlauncher_ui::Pixels = px(420.);
const POPUP_LIST_MAX: axlauncher_ui::Pixels = px(420.);

pub(in crate::panel) struct DownloadIndicator {
    panel: Entity<DownloadsPanel>,
    compact: bool,
}

impl DownloadIndicator {
    pub(in crate::panel) fn new(panel: Entity<DownloadsPanel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&panel, |_, _, cx| cx.notify()).detach();
        Self {
            panel,
            compact: false,
        }
    }

    pub(in crate::panel) fn for_title(
        indicator: &Entity<Self>,
        frame: NavigationFrame,
        cx: &mut App,
    ) -> AnyElement {
        let compact = frame.shows_top_menu();
        let element = indicator.clone().into_any_element();
        if indicator.read(cx).compact == compact {
            return element;
        }
        indicator.update(cx, |view, cx| {
            view.compact = compact;
            cx.notify();
        });
        element
    }
}

fn trigger(
    panel: &Entity<DownloadsPanel>,
    open: bool,
    compact_shrink: Option<f32>,
    cx: &App,
) -> AnyElement {
    let panel = panel.read(cx);
    let Some(task) = panel.featured_task() else {
        return title_download_idle(open, compact_shrink.unwrap_or_default(), cx)
            .id("download-center-trigger")
            .debug_selector(|| "download-center-trigger".into())
            .cursor_pointer()
            .into_any_element();
    };
    let rate = panel.task_speed(task.id());
    let speed = (rate > 0.).then(|| speed_label(rate).into());
    title_download_active(
        super::summary::task_title(task, cx),
        speed,
        panel.unfinished().count(),
        task_percent(task),
        compact_shrink,
        cx,
    )
    .id("download-center-trigger")
    .debug_selector(|| "download-center-trigger".into())
    .cursor_pointer()
    .into_any_element()
}

impl Render for DownloadIndicator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let active = self.panel.read(cx).featured_task().is_some();
        let compact_shrink = self
            .compact
            .then(|| axlauncher_ui::motion::swap_progress("download-glyph", active, window, cx));
        let (shown, opened) = (self.panel.clone(), self.panel.clone());
        quiet_view_popover(
            "download-center",
            Anchor::TopRight,
            move |open, cx| trigger(&shown, open, compact_shrink, cx),
            move |_, cx| {
                let panel = opened.clone();
                cx.new(|cx| DownloadPopup::new(panel, cx))
            },
        )
    }
}

struct DownloadPopup {
    panel: Entity<DownloadsPanel>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for DownloadPopup {}

impl Focusable for DownloadPopup {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DownloadPopup {
    fn new(panel: Entity<DownloadsPanel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&panel, |_, _, cx| cx.notify()).detach();
        Self {
            panel,
            focus: cx.focus_handle(),
        }
    }

    fn open_page(&mut self, task: Option<TaskId>, cx: &mut Context<'_, Self>) {
        self.panel
            .update(cx, |panel, cx| panel.show_tasks(task, cx));
        cx.emit(DismissEvent);
    }

    fn row(&self, task: &TaskSnapshot, cx: &Context<'_, Self>) -> AnyElement {
        let id = task.id();
        let running = task.state() == TaskState::Running;
        let dot = if running {
            cx.theme().success
        } else {
            cx.theme().primary
        };
        let phase = if running && task.cancellable() {
            tr(cx, phase_key(task)).to_owned()
        } else {
            task_status(task, cx)
        };
        let cancel = library::icon_button(
            "cancel-download",
            DesignIcon::X,
            tr(cx, "downloads.cancel"),
            cx,
        )
        .disabled(!task.cancellable() || !running)
        .on_click(cx.listener(move |view, _, _, cx| {
            cx.stop_propagation();
            view.panel.update(cx, |panel, cx| panel.cancel_task(id, cx));
        }));
        let progress = match task_percent(task) {
            Some(percent) => ProgressState::Determinate(percent),
            None => ProgressState::Indeterminate,
        };
        title_popup_row(false, cx)
            .id(axlauncher_ui::ElementId::Name(id.to_string().into()))
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.open_page(Some(id), cx)))
            .child(
                h_flex()
                    .gap_2()
                    .child(title_popup_row_name(
                        dot,
                        super::summary::task_title(task, cx),
                        cx,
                    ))
                    .child(cancel),
            )
            .child(title_popup_detail_line(
                title_popup_detail(phase, cx),
                title_popup_detail(progress_text(task, cx), cx),
            ))
            .child(quiet_progress(
                "download-progress",
                super::summary::task_title(task, cx),
                progress,
                cx,
            ))
            .into_any_element()
    }
}

fn progress_text(task: &TaskSnapshot, cx: &App) -> String {
    let Some(stage) = active_stage(task) else {
        return String::new();
    };
    if stage.bytes_received() > 0 || stage.bytes_expected() > 0 {
        return byte_label(stage.bytes_received(), stage.bytes_expected());
    }
    if stage.files_expected() == 0 {
        return match received(task) {
            0 => String::new(),
            bytes => byte_label(bytes, 0),
        };
    }
    let processed = stage.files_done().saturating_add(stage.files_failed());
    interpolate(
        tr(cx, "downloads.files"),
        &[
            ("done", &processed.to_string()),
            ("total", &stage.files_expected().to_string()),
        ],
    )
}

impl Render for DownloadPopup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let panel = self.panel.read(cx);
        let tasks: Vec<_> = panel.unfinished().cloned().collect();
        let speed = panel.speed;
        let popup = title_popup(POPUP_WIDTH, cx).track_focus(&self.focus);
        if tasks.is_empty() {
            return popup
                .child(title_popup_empty(tr(cx, "downloads.none-active"), cx))
                .child(
                    title_popup_footer(tr(cx, "downloads.history"), cx)
                        .id("download-history")
                        .cursor_pointer()
                        .on_click(cx.listener(|view, _, _, cx| view.open_page(None, cx))),
                );
        }
        let header = title_popup_header(tr(cx, "navigation.downloads"), cx)
            .child(title_count_badge(tasks.len(), cx))
            .when(speed > 0., |row| {
                row.child(title_popup_detail(speed_label(speed), cx))
            });
        let rows: Vec<_> = tasks.iter().map(|task| self.row(task, cx)).collect();
        popup
            .child(header)
            .child(
                div()
                    .id("download-popup-list")
                    .max_h(POPUP_LIST_MAX)
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(
                title_popup_footer(tr(cx, "downloads.details"), cx)
                    .id("download-details")
                    .cursor_pointer()
                    .on_click(cx.listener(|view, _, _, cx| view.open_page(None, cx))),
            )
    }
}
