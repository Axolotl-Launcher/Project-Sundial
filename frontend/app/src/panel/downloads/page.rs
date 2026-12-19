// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Projects the desktop download center into the title bar and the Downloads page.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use axlauncher_core::desktop::downloads::{
    self, DownloadCenter, DownloadTaskKind, DownloadTasksChanged, NeedsAction, TaskId,
    TaskSnapshot, TaskState,
};
use axlauncher_core::desktop::events::{DesktopEvents, EventScope, EventView};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, AsyncApp, BackgroundExecutor, Button, Context, DesignIcon, EventEmitter,
    Icon, IntoElement, Label, PageLayout, Render, ScrollHandle, Sizable, TagKind, Task, WeakEntity,
    Window, div, h_flex, library, px, tag, v_flex,
};

use crate::event_subscriptions::PanelSubscriptions;
use crate::i18n::{interpolate, tr};

#[path = "indicator.rs"]
mod indicator;
#[path = "summary.rs"]
mod summary;
#[path = "task_card.rs"]
mod task_card;
pub(super) use indicator::DownloadIndicator;
use task_card::TaskCard;

const SAMPLE_INTERVAL: Duration = Duration::from_millis(300);
const MIB: f64 = 1024. * 1024.;

#[derive(Clone, Copy)]
pub(super) enum ManualAction {
    Skip(TaskId),
    Abandon(TaskId),
    ChooseOptions(TaskId),
    Review(TaskId),
    OpenManual(TaskId),
    Retry(TaskId),
}

impl EventEmitter<ManualAction> for DownloadsPanel {}

/// A destination the download center asks the shell to show.
#[derive(Clone, Copy)]
pub(super) enum PageRequest {
    Tasks,
    Limits,
}

impl EventEmitter<PageRequest> for DownloadsPanel {}

pub(super) struct DownloadsPanel {
    center: DownloadCenter,
    revision: u64,
    tasks: Vec<TaskSnapshot>,
    sampler: Option<Task<()>>,
    sampled: (Instant, u64),
    speed: f64,
    task_speeds: HashMap<TaskId, f64>,
    featured: Option<TaskId>,
    located: Option<TaskId>,
    scroll: ScrollHandle,
    _subscription: PanelSubscriptions,
}

impl DownloadsPanel {
    pub(super) fn new(events: &DesktopEvents, cx: &mut Context<'_, Self>) -> Self {
        let mut subscription = PanelSubscriptions::new(EventScope::Downloads);
        subscription.subscribe_latest(events, "downloads", Self::changed, cx);
        let center = events.download_center();
        let (revision, tasks) = center.snapshot();
        let mut panel = Self {
            center,
            revision,
            tasks,
            sampler: None,
            sampled: (Instant::now(), 0),
            speed: 0.,
            task_speeds: HashMap::new(),
            featured: None,
            located: None,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        };
        panel.featured = summary::featured(&panel.tasks, None);
        if panel.running() {
            panel.start_sampler(cx);
        }
        panel
    }

    fn changed(&mut self, event: &EventView<DownloadTasksChanged>, cx: &mut Context<'_, Self>) {
        if event.payload().revision() > self.revision {
            self.refresh(cx);
        }
    }

    fn apply(&mut self, revision: u64, tasks: Vec<TaskSnapshot>) {
        (self.revision, self.tasks) = (revision, tasks);
        self.featured = summary::featured(&self.tasks, self.featured);
    }

    fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        let (revision, tasks) = self.center.snapshot();
        self.apply(revision, tasks);
        if self.sampler.is_none() && self.running() {
            self.start_sampler(cx);
        }
        cx.notify();
    }

    fn start_sampler(&mut self, cx: &mut Context<'_, Self>) {
        self.sampled = (Instant::now(), downloads::bytes_received());
        let executor = cx.background_executor().clone();
        self.sampler =
            Some(cx.spawn(async move |view, cx| Self::sample_until_idle(executor, view, cx).await));
    }

    fn running(&self) -> bool {
        self.tasks
            .iter()
            .any(|task| task.state() == TaskState::Running)
    }

    /// Tasks that have not reached a terminal state, newest first.
    fn unfinished(&self) -> impl Iterator<Item = &TaskSnapshot> {
        self.tasks.iter().filter(|task| !task.state().is_finished())
    }

    fn featured_task(&self) -> Option<&TaskSnapshot> {
        let id = self.featured?;
        self.tasks.iter().find(|task| task.id() == id)
    }

    fn task_speed(&self, id: TaskId) -> f64 {
        self.task_speeds.get(&id).copied().unwrap_or_default()
    }

    /// Opens the Downloads page, scrolled to `task` when it is still listed.
    fn show_tasks(&mut self, task: Option<TaskId>, cx: &mut Context<'_, Self>) {
        self.located = task;
        let index = task.and_then(|id| self.tasks.iter().position(|listed| listed.id() == id));
        if let Some(index) = index {
            self.scroll.scroll_to_item(index);
        }
        cx.emit(PageRequest::Tasks);
        cx.notify();
    }

    fn cancel_task(&mut self, id: TaskId, cx: &mut Context<'_, Self>) {
        self.center.cancel(id);
        self.refresh(cx);
    }

    fn clear_finished(
        &mut self,
        _: &axlauncher_ui::ClickEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.center.clear_finished();
        self.refresh(cx);
    }

    fn measure_tasks(&mut self, latest: &[TaskSnapshot], elapsed: f64) {
        let previous: HashMap<_, _> = self
            .tasks
            .iter()
            .map(|task| (task.id(), received(task)))
            .collect();
        self.task_speeds = latest
            .iter()
            .filter(|task| task.state() == TaskState::Running)
            .map(|task| {
                let bytes = received(task);
                let start = previous.get(&task.id()).copied().unwrap_or(bytes);
                (task.id(), rate(start, bytes, elapsed))
            })
            .collect();
    }

    fn sample(&mut self, cx: &mut Context<'_, Self>) -> bool {
        let now = Instant::now();
        let bytes = downloads::bytes_received();
        let elapsed = now.duration_since(self.sampled.0).as_secs_f64();
        let (revision, tasks) = self.center.snapshot();
        self.measure_tasks(&tasks, elapsed);
        self.apply(revision, tasks);
        let running = self.running();
        self.speed = if running && elapsed > 0. {
            bytes.saturating_sub(self.sampled.1) as f64 / elapsed
        } else {
            0.
        };
        self.sampled = (now, bytes);
        if !running {
            self.sampler = None;
            self.task_speeds.clear();
        }
        cx.notify();
        running
    }
}

fn rate(start: u64, bytes: u64, elapsed: f64) -> f64 {
    if elapsed > 0. {
        bytes.saturating_sub(start) as f64 / elapsed
    } else {
        0.
    }
}

fn received(task: &TaskSnapshot) -> u64 {
    task.stages().iter().fold(0, |total, stage| {
        total.saturating_add(stage.bytes_received())
    })
}

impl DownloadsPanel {
    async fn sample_until_idle(
        executor: BackgroundExecutor,
        view: WeakEntity<Self>,
        cx: &mut AsyncApp,
    ) {
        while {
            executor.timer(SAMPLE_INTERVAL).await;
            matches!(view.update(cx, Self::sample), Ok(true))
        } {}
    }

    fn header_tools(&self, cx: &Context<'_, Self>) -> axlauncher_ui::Div {
        let active = self.unfinished().count();
        let has_history = self.tasks.iter().any(|task| task.state().is_finished());
        let count = interpolate(
            tr(cx, "downloads.active-count"),
            &[("count", &active.to_string())],
        );
        let speed = h_flex()
            .gap_2()
            .child(
                Icon::new(DesignIcon::ArrowDownToLine)
                    .size(px(16.))
                    .text_color(cx.theme().success),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(axlauncher_ui::FontWeight::BOLD)
                    .child(summary::speed_label(self.speed)),
            );
        let clear = library::button("clear-finished-downloads", library::Tone::Subtle, cx)
            .icon(DesignIcon::Trash)
            .label(tr(cx, "downloads.clear"))
            .on_click(cx.listener(Self::clear_finished));
        let limits = library::button("download-limits", library::Tone::Subtle, cx)
            .icon(DesignIcon::SlidersHorizontal)
            .label(tr(cx, "downloads.limits"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PageRequest::Limits)));
        h_flex()
            .gap_3()
            .flex_wrap()
            .when(active > 0, |row| {
                row.child(tag("downloads-active", TagKind::Snapshot, count, cx))
            })
            .child(div().flex_1())
            .when(self.running(), |row| row.child(speed))
            .when(has_history, |row| row.child(clear))
            .child(limits)
    }
}

impl Render for DownloadsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let layout = PageLayout::new(window);
        let muted = cx.theme().muted_foreground;
        let cards: Vec<_> = self
            .tasks
            .iter()
            .cloned()
            .map(|task| {
                let speed = self.task_speed(task.id());
                let located = self.located == Some(task.id());
                let actions = self.actions(&task, cx);
                TaskCard::new(task, speed, located, actions)
            })
            .collect();
        v_flex()
            .size_full()
            .min_h_0()
            .child(layout.header(tr(cx, "downloads.title"), self.header_tools(cx), cx))
            .child(
                v_flex()
                    .id("downloads-scroll")
                    .flex_1()
                    .min_h_0()
                    .px(layout.inset())
                    .pb_4()
                    .gap_3()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .when(self.tasks.is_empty(), |page| {
                        page.child(Label::new(tr(cx, "downloads.empty")).text_color(muted))
                    })
                    .children(cards),
            )
    }
}

impl DownloadsPanel {
    fn actions(&self, task: &TaskSnapshot, cx: &Context<'_, Self>) -> Vec<Button> {
        if !task.cancellable() {
            return Vec::new();
        }
        let id = task.id();
        let panel = cx.entity().downgrade();
        let TaskState::NeedsAction(action) = task.state() else {
            return vec![cancel_button(id, panel, cx)];
        };
        let options = task_actions(action, id, task.kind());
        options
            .into_iter()
            .map(|(name, label, action)| manual_button(name, label, action, panel.clone(), cx))
            .collect()
    }
}

fn task_actions(
    action: NeedsAction,
    id: TaskId,
    kind: DownloadTaskKind,
) -> Vec<(&'static str, &'static str, ManualAction)> {
    let mut actions = match action {
        NeedsAction::ChooseOptions { .. } => vec![(
            "choose-options",
            "downloads.choose-options",
            ManualAction::ChooseOptions(id),
        )],
        NeedsAction::Review => vec![("review", "downloads.review", ManualAction::Review(id))],
        NeedsAction::ManualFiles { .. } => vec![(
            "resolve",
            "modpack-attempt.resolve",
            ManualAction::OpenManual(id),
        )],
        NeedsAction::Retry => vec![("retry", "modpacks.retry", ManualAction::Retry(id))],
    };
    if matches!(action, NeedsAction::ManualFiles { .. }) && kind != DownloadTaskKind::ModpackUpgrade
    {
        actions.push(("skip", "downloads.skip", ManualAction::Skip(id)));
    }
    actions.push(("abandon", "downloads.abandon", ManualAction::Abandon(id)));
    actions
}

fn manual_button(
    id: &'static str,
    label: &'static str,
    action: ManualAction,
    panel: WeakEntity<DownloadsPanel>,
    cx: &App,
) -> Button {
    Button::new(id)
        .small()
        .label(tr(cx, label))
        .on_click(move |_, _, cx| {
            if let Some(panel) = panel.upgrade() {
                panel.update(cx, |_, cx| cx.emit(action));
            }
        })
}

fn cancel_button(id: TaskId, panel: WeakEntity<DownloadsPanel>, cx: &App) -> Button {
    Button::new("cancel")
        .small()
        .icon(DesignIcon::X)
        .label(tr(cx, "downloads.cancel"))
        .on_click(move |_, _, cx| {
            if let Some(panel) = panel.upgrade() {
                panel.update(cx, |view, cx| view.cancel_task(id, cx));
            }
        })
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/downloads/page.rs"]
mod tests;
