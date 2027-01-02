// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{
    DownloadTaskKind, NeedsAction, StageKind, StageSnapshot, StageState, TaskSnapshot, TaskState,
};
use axlauncher_ui as gpui;
use axlauncher_ui::kit::component::Colorize;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, ButtonVariants, DesignIcon, ElementId, FontWeight, Hsla, Icon,
    IntoElement, Label, Pixels, ProgressState, RenderOnce, SurfaceLevels, Window, div, h_flex, px,
    quiet_progress, v_flex,
};

use super::artwork::{HeaderArt, INNER_RADIUS};
use super::summary::{byte_label, kind_key, speed_label, stage_key, stage_percent};
use crate::i18n::{interpolate, tr};

const STAGE_NAME_WIDTH: Pixels = px(156.);
const STAGE_PERCENT_WIDTH: Pixels = px(56.);
const STAGE_BYTES_WIDTH: Pixels = px(176.);
const STAGE_FILES_WIDTH: Pixels = px(150.);
const STAGE_STATUS_WIDTH: Pixels = px(72.);
const STAGE_HEIGHT: Pixels = px(38.);

#[derive(IntoElement)]
pub(super) struct TaskCard {
    pub(super) task: TaskSnapshot,
    pub(super) speed: f64,
    pub(super) actions: Vec<Button>,
    pub(super) artwork: HeaderArt,
    pub(super) expansion: f32,
    pub(super) sweep: Option<f32>,
}

impl TaskCard {
    fn status_color(&self, cx: &App) -> Hsla {
        match self.task.state() {
            TaskState::Failed => cx.theme().danger,
            TaskState::Completed => cx.theme().success,
            TaskState::Cancelled => cx.theme().muted_foreground,
            TaskState::Running | TaskState::NeedsAction(_) => cx.theme().primary,
        }
    }
}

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
        let rounded = visible_stages(&self.task, self.expansion).is_empty();
        let muted = cx.theme().muted_foreground;
        let status_color = self.status_color(cx);
        let well =
            axlauncher_ui::card_art(cx).child(Icon::new(kind_icon(self.task.kind())).size(px(20.)));
        let title = v_flex().min_w(px(114.)).flex_1().child(
            div()
                .truncate()
                .text_base()
                .font_weight(FontWeight::BOLD)
                .child(self.task.label().to_owned()),
        );
        let kind = tr(cx, kind_key(self.task.kind()));
        let description = match (&self.artwork.target, self.task.kind()) {
            (Some(name), DownloadTaskKind::ContentInstall) => format!("{kind} · {name}"),
            _ => kind.to_owned(),
        };
        let status = h_flex()
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(description)
                    .text_sm()
                    .text_color(muted),
            )
            .gap_2()
            .child(
                div()
                    .size(px(6.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(status_color),
            )
            .child(
                Label::new(task_status(&self.task, cx))
                    .text_sm()
                    .text_color(status_color),
            );
        let title = title.child(status);
        let content = h_flex()
            .w_full()
            .gap_3()
            .px_5()
            .py_3()
            .flex_wrap()
            .child(self.artwork.stack(well))
            .child(title)
            .when(self.task.state() == TaskState::Running, |row| {
                row.child(speed_badge(self.speed, cx))
            })
            .children(self.actions.drain(..).map(|button| button.ghost()));
        self.artwork
            .banner(content, rounded, self.expansion, cx)
            .when(self.task.state() == TaskState::Completed, |header| {
                header.opacity(0.8)
            })
    }
}

fn speed_badge(speed: f64, cx: &App) -> gpui::Div {
    div()
        .debug_selector(|| "download-speed".into())
        .w(px(148.))
        .flex_shrink_0()
        .text_right()
        .text_color(if cx.theme().is_dark() {
            gpui::rgb(0xFFFFFF).into()
        } else {
            cx.theme().foreground
        })
        .text_size(px(18.))
        .font_weight(FontWeight::BOLD)
        .child(speed_label(speed))
}

pub(super) fn visible_stages(task: &TaskSnapshot, expansion: f32) -> &[StageSnapshot] {
    if expansion > 0. {
        return task.stages();
    }
    if task.state() != TaskState::Running {
        return &[];
    }
    task.stages()
        .iter()
        .find(|stage| stage.state() == StageState::Running)
        .map_or(&[], std::slice::from_ref)
}

impl RenderOnce for TaskCard {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let surfaces = SurfaceLevels::current(cx);
        let header = self.header(cx);
        let stages = visible_stages(&self.task, self.expansion);
        let pinned = visible_stages(&self.task, 0.)
            .first()
            .map(|stage| stage.kind());
        let narrow = window.viewport_size().width < px(980.);
        let rows = stages.iter().copied().enumerate().map(|(index, stage)| {
            let pinned_row = Some(stage.kind()) == pinned;
            let amount = self.expansion.max(f32::from(pinned_row));
            v_flex()
                .w_full()
                .flex_shrink_0()
                .overflow_hidden()
                .h(STAGE_HEIGHT * amount)
                .opacity(amount)
                .child(render_stage(
                    stage,
                    narrow,
                    self.task.cancelling(),
                    (index, index + 1 == stages.len()),
                    self.sweep,
                    cx,
                ))
        });
        axlauncher_ui::instance_card(
            ElementId::Name(self.task.id().to_string().into()),
            false,
            cx,
        )
        .w_full()
        .bg(surfaces.card)
        .border_1()
        .border_color(surfaces.border)
        .rounded(INNER_RADIUS + px(1.))
        .child(header)
        .when(!stages.is_empty(), |card| {
            card.child(
                v_flex()
                    .debug_selector(|| "download-stages".into())
                    .bg(surfaces.card)
                    .rounded_b(INNER_RADIUS)
                    .children(rows),
            )
        })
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
    position: (usize, bool),
    sweep: Option<f32>,
    cx: &App,
) -> impl IntoElement + use<> {
    let label = tr(cx, stage_key(stage.kind()));
    let state = stage.state();
    let (status, status_color) = stage_status(state, cancelling, cx);
    let text = if matches!(
        state,
        StageState::Pending | StageState::Skipped | StageState::Done
    ) {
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
    stage_row(
        stage.kind(),
        state,
        position,
        sweep.filter(|_| !cancelling),
        cx,
    )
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

fn stage_row(
    kind: StageKind,
    state: StageState,
    (index, last): (usize, bool),
    sweep: Option<f32>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let card = SurfaceLevels::current(cx).card;
    h_flex()
        .id(ElementId::named_usize("download-stage", kind as usize))
        .flex_shrink_0()
        .h(STAGE_HEIGHT)
        .when(last, |row| row.rounded_b(INNER_RADIUS))
        .relative()
        .px_5()
        .gap_3()
        .when(index.is_multiple_of(2), |row| {
            row.bg(cx.theme().foreground.mix_oklab(card, 0.08))
        })
        .when_some(
            sweep.filter(|_| state == StageState::Running),
            |row, phase| row.child(super::artwork::sweep(last, phase, cx)),
        )
        .when(state == StageState::Done, |row| row.opacity(0.74))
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

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/downloads/task_card.rs"]
mod tests;
