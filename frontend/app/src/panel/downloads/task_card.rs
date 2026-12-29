// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Displays one download and its planned stages.

use axlauncher_core::desktop::downloads::{
    DownloadTaskKind, NeedsAction, StageKind, StageSnapshot, StageState, TaskSnapshot, TaskState,
};
use axlauncher_core::desktop::installation::InstallPurpose;
use axlauncher_ui as gpui;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, DesignIcon, ElementId, FontWeight, Hsla, Icon, IntoElement, Label,
    Pixels, ProgressState, RenderOnce, SurfaceLevels, Window, div, h_flex, px, quiet_progress,
    v_flex,
};

use super::summary::{byte_label, speed_label, stage_percent};
use crate::i18n::{interpolate, tr};

const STAGE_NAME_WIDTH: Pixels = px(156.);
const STAGE_PERCENT_WIDTH: Pixels = px(56.);
const STAGE_BYTES_WIDTH: Pixels = px(176.);
const STAGE_FILES_WIDTH: Pixels = px(150.);
const STAGE_STATUS_WIDTH: Pixels = px(72.);
const STAGE_HEIGHT: Pixels = px(34.);
const CARD_RADIUS: Pixels = px(18.);
const WELL_SIZE: Pixels = px(42.);

#[derive(IntoElement)]
pub(super) struct TaskCard {
    task: TaskSnapshot,
    speed: f64,
    located: bool,
    actions: Vec<Button>,
}

impl TaskCard {
    pub(super) fn new(task: TaskSnapshot, speed: f64, located: bool, actions: Vec<Button>) -> Self {
        Self {
            task,
            speed,
            located,
            actions,
        }
    }

    fn status_color(&self, cx: &App) -> Hsla {
        match self.task.state() {
            TaskState::Failed => cx.theme().danger,
            TaskState::Completed => cx.theme().success,
            TaskState::Cancelled => cx.theme().muted_foreground,
            TaskState::Running | TaskState::NeedsAction(_) => cx.theme().primary,
        }
    }
}

/// The task's state as the page and the title bar popup word it.
pub(super) fn task_status(task: &TaskSnapshot, cx: &App) -> String {
    let key = match task.state() {
        TaskState::Running if task.cancellable() => "downloads.running",
        TaskState::Running if task.cancelling() => "downloads.cancelling",
        TaskState::Running => "downloads.finishing",
        TaskState::Completed => "downloads.completed",
        TaskState::Failed => "downloads.failed",
        TaskState::Cancelled => "downloads.cancelled",
        TaskState::NeedsAction(NeedsAction::Retry) => "downloads.retry",
        TaskState::NeedsAction(NeedsAction::Review) => "downloads.review-status",
        TaskState::NeedsAction(NeedsAction::ChooseOptions { count }) => {
            return interpolate(
                tr(cx, "downloads.choose-options-status"),
                &[("count", &count.to_string())],
            );
        }
        TaskState::NeedsAction(NeedsAction::ManualFiles { count }) => {
            return interpolate(tr(cx, "downloads.manual"), &[("count", &count.to_string())]);
        }
    };
    tr(cx, key).to_owned()
}

impl TaskCard {
    fn header(&mut self, cx: &App) -> gpui::Div {
        let muted = cx.theme().muted_foreground;
        let surfaces = SurfaceLevels::current(cx);
        let status_color = self.status_color(cx);
        let well = h_flex()
            .size(WELL_SIZE)
            .flex_shrink_0()
            .justify_center()
            .rounded(px(12.))
            .bg(surfaces.raised)
            .child(Icon::new(kind_icon(self.task.kind())).size(px(20.)));
        let title = v_flex()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .truncate()
                    .text_base()
                    .font_weight(FontWeight::BOLD)
                    .child(self.task.label().to_owned()),
            )
            .child(
                Label::new(tr(cx, kind_key(self.task.kind())))
                    .text_sm()
                    .text_color(muted),
            );
        let status = h_flex()
            .flex_shrink_0()
            .gap_2()
            .child(div().size(px(6.)).rounded_full().bg(status_color))
            .child(
                Label::new(task_status(&self.task, cx))
                    .text_sm()
                    .text_color(status_color),
            );
        let running = self.task.state() == TaskState::Running;
        h_flex()
            .gap_3()
            .px_5()
            .py_3()
            .flex_wrap()
            .child(well)
            .child(title)
            .child(status)
            .when(self.speed > 0. && running, |row| {
                row.child(
                    Label::new(speed_label(self.speed))
                        .text_sm()
                        .text_color(muted),
                )
            })
            .children(std::mem::take(&mut self.actions))
    }
}

impl RenderOnce for TaskCard {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let surfaces = SurfaceLevels::current(cx);
        let border = if self.located {
            cx.theme().primary
        } else {
            surfaces.border
        };
        let header = self.header(cx);
        let narrow = window.viewport_size().width < px(980.);
        v_flex()
            .id(ElementId::Name(self.task.id().to_string().into()))
            .flex_shrink_0()
            .pb_2()
            .bg(surfaces.card)
            .border_1()
            .border_color(border)
            .rounded(CARD_RADIUS)
            .child(header)
            .child(
                v_flex().px_3().children(
                    self.task
                        .stages()
                        .iter()
                        .copied()
                        .map(|stage| render_stage(stage, narrow, self.task.cancelling(), cx)),
                ),
            )
    }
}

fn kind_icon(kind: DownloadTaskKind) -> DesignIcon {
    match kind {
        DownloadTaskKind::Modpack | DownloadTaskKind::ModpackUpgrade => DesignIcon::Package,
        DownloadTaskKind::Install { .. } => DesignIcon::Box,
        DownloadTaskKind::ContentSwitch
        | DownloadTaskKind::ContentInstall
        | DownloadTaskKind::ContentUpgrade
        | DownloadTaskKind::CatalogFile => DesignIcon::Puzzle,
        DownloadTaskKind::RoomHelper => DesignIcon::Network,
        DownloadTaskKind::Diagnostic => DesignIcon::Activity,
    }
}

fn stage_mark(state: StageState, cx: &App) -> Icon {
    let (icon, color) = match state {
        StageState::Pending | StageState::Skipped => {
            (DesignIcon::Circle, cx.theme().muted_foreground)
        }
        StageState::Running => (DesignIcon::ArrowDownToLine, cx.theme().primary),
        StageState::Done => (DesignIcon::CircleCheck, cx.theme().success),
        StageState::Failed => (DesignIcon::CircleX, cx.theme().danger),
    };
    Icon::new(icon).size(px(15.)).text_color(color)
}

fn stage_status_key(state: StageState, cancelling: bool) -> &'static str {
    if state == StageState::Running && cancelling {
        return "downloads.cancelling";
    }
    match state {
        StageState::Pending => "downloads.stage.pending",
        StageState::Running => "downloads.running",
        StageState::Done => "downloads.completed",
        StageState::Skipped => "downloads.stage.skipped",
        StageState::Failed => "downloads.failed",
    }
}

/// The status word of a stage and the color that marks it.
fn stage_status(state: StageState, cancelling: bool, cx: &App) -> (&'static str, Hsla) {
    let muted = cx.theme().muted_foreground;
    let color = match state {
        StageState::Pending | StageState::Skipped => muted,
        StageState::Running => cx.theme().primary,
        StageState::Done => cx.theme().success,
        StageState::Failed => cx.theme().danger,
    };
    (stage_status_key(state, cancelling), color)
}

fn file_count(stage: StageSnapshot, cx: &App) -> Option<String> {
    let total = stage.files_expected();
    let processed = stage.files_done().saturating_add(stage.files_failed());
    (total > 0).then(|| {
        interpolate(
            tr(cx, "downloads.files"),
            &[
                ("done", &processed.to_string()),
                ("total", &total.to_string()),
            ],
        )
    })
}

fn stage_cell(width: Pixels, value: Option<String>, cx: &App) -> gpui::Div {
    div()
        .w(width)
        .flex_shrink_0()
        .text_right()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .children(value)
}

fn render_stage(
    stage: StageSnapshot,
    narrow: bool,
    cancelling: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let label = tr(cx, stage_key(stage.kind()));
    let state = stage.state();
    let (status, status_color) = stage_status(state, cancelling, cx);
    let text = if matches!(state, StageState::Pending | StageState::Skipped) {
        cx.theme().muted_foreground
    } else {
        cx.theme().foreground
    };
    let received = stage.bytes_received();
    let bytes = (received > 0).then(|| byte_label(received, stage.bytes_expected()));
    let progress = stage_progress(stage);
    let percent = progress
        .and_then(shown_percent)
        .map(|value| format!("{value:.0}%"));
    h_flex()
        .id(ElementId::named_usize(
            "download-stage",
            stage.kind() as usize,
        ))
        .h(STAGE_HEIGHT)
        .px_3()
        .gap_3()
        .rounded(px(9.))
        .when(state == StageState::Running, |row| {
            row.bg(SurfaceLevels::current(cx).raised)
        })
        .child(stage_mark(state, cx))
        .child(
            div()
                .w(STAGE_NAME_WIDTH)
                .flex_shrink_0()
                .truncate()
                .text_sm()
                .text_color(text)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(48.))
                .children(progress.map(|state| quiet_progress("stage-progress", label, state, cx))),
        )
        .child(stage_cell(STAGE_PERCENT_WIDTH, percent, cx))
        .when(!narrow, |row| {
            row.child(stage_cell(STAGE_BYTES_WIDTH, bytes, cx))
                .child(stage_cell(STAGE_FILES_WIDTH, file_count(stage, cx), cx))
        })
        .child(
            div()
                .w(STAGE_STATUS_WIDTH)
                .flex_shrink_0()
                .text_right()
                .text_sm()
                .text_color(status_color)
                .child(tr(cx, status)),
        )
}

fn shown_percent(progress: ProgressState) -> Option<f32> {
    match progress {
        ProgressState::Determinate(value) => Some(value),
        ProgressState::Success => Some(100.),
        ProgressState::Error(value) => value,
        ProgressState::Indeterminate => None,
    }
}

fn stage_progress(stage: StageSnapshot) -> Option<ProgressState> {
    let ratio = stage_percent(stage);
    match stage.state() {
        StageState::Pending | StageState::Skipped => None,
        StageState::Running => {
            Some(ratio.map_or(ProgressState::Indeterminate, ProgressState::Determinate))
        }
        StageState::Done => Some(ProgressState::Success),
        StageState::Failed => Some(ProgressState::Error(ratio)),
    }
}

fn stage_key(stage: StageKind) -> &'static str {
    match stage {
        StageKind::ResolvePack => "downloads.stage.resolve-pack",
        StageKind::PackArchive => "downloads.stage.pack-archive",
        StageKind::PackFiles => "downloads.stage.pack-files",
        StageKind::ManualFiles => "downloads.stage.manual-files",
        StageKind::Overrides => "downloads.stage.overrides",
        StageKind::GameMetadata => "downloads.stage.game-metadata",
        StageKind::LoaderInstaller => "downloads.stage.loader-installer",
        StageKind::GameFiles => "downloads.stage.game-files",
        StageKind::JavaRuntime => "downloads.stage.java",
        StageKind::LoaderProcessors => "downloads.stage.processors",
        StageKind::ContentFiles => "downloads.stage.content",
        StageKind::Publish => "downloads.stage.publish",
    }
}

fn kind_key(kind: DownloadTaskKind) -> &'static str {
    match kind {
        DownloadTaskKind::Install { purpose } => match purpose {
            InstallPurpose::Profile | InstallPurpose::GamePreparation => "downloads.kind.install",
            InstallPurpose::Repair => "downloads.kind.repair",
            InstallPurpose::NewInstance => "downloads.kind.new-instance",
            InstallPurpose::JavaRuntime => "downloads.stage.java",
        },
        DownloadTaskKind::Modpack => "downloads.kind.modpack",
        DownloadTaskKind::ModpackUpgrade => "downloads.kind.modpack-upgrade",
        DownloadTaskKind::ContentSwitch => "downloads.kind.switch",
        DownloadTaskKind::ContentInstall => "downloads.kind.content-install",
        DownloadTaskKind::ContentUpgrade => "downloads.kind.upgrade",
        DownloadTaskKind::CatalogFile => "downloads.kind.catalog",
        DownloadTaskKind::RoomHelper => "downloads.kind.room-helper",
        DownloadTaskKind::Diagnostic => "downloads.kind.diagnostic",
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/downloads/task_card.rs"]
mod tests;
