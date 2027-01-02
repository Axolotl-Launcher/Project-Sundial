// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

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
    IntoElement, Label, PageLayout, Render, ScrollHandle, Task, WeakEntity, Window, v_flex,
};

use crate::event_subscriptions::PanelSubscriptions;
use crate::i18n::{interpolate, tr};

#[path = "artwork.rs"]
pub(super) mod artwork;
#[path = "indicator.rs"]
mod indicator;
#[path = "sources.rs"]
mod sources;
#[path = "summary.rs"]
mod summary;
#[path = "task_card.rs"]
mod task_card;
#[path = "toolbar.rs"]
mod toolbar;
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

#[derive(Clone, Copy)]
pub(super) enum PageRequest {
    Tasks,
    Limits,
}

impl EventEmitter<PageRequest> for DownloadsPanel {}

pub(super) struct DownloadsPanel {
    artwork: artwork::Artwork,
    center: DownloadCenter,
    revision: u64,
    tasks: Vec<TaskSnapshot>,
    visible: bool,
    folds: HashMap<TaskId, bool>,
    sources_open: bool,
    sources: Vec<downloads::SourceStatus>,
    sampler: Option<Task<()>>,
    sampled: (Instant, u64),
    speed: f64,
    task_speeds: HashMap<TaskId, f64>,
    featured: Option<TaskId>,
    history: bool,
    pending_scroll: Option<TaskId>,
    scroll: ScrollHandle,
    _subscription: PanelSubscriptions,
}

impl DownloadsPanel {
    pub(super) fn new(
        events: &DesktopEvents,
        instance: Box<artwork::InstanceArt>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut subscription = PanelSubscriptions::new(EventScope::Downloads);
        subscription.subscribe_latest(events, "downloads", Self::changed, cx);
        let center = events.download_center();
        let (revision, tasks) = center.snapshot();
        let mut panel = Self {
            center,
            artwork: artwork::Artwork::new(instance, cx),
            revision,
            tasks,
            visible: false,
            folds: HashMap::new(),
            sources_open: false,
            sources: Vec::new(),
            sampler: None,
            sampled: (Instant::now(), 0),
            speed: 0.,
            task_speeds: HashMap::new(),
            featured: None,
            history: false,
            pending_scroll: None,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        };
        panel.featured = summary::featured(&panel.tasks, None);
        if panel.running() {
            panel.start_sampler(cx);
        }
        panel
    }

    pub(super) fn set_visible(&mut self, visible: bool, cx: &mut Context<'_, Self>) {
        self.visible = visible;
        if visible {
            self.refresh(cx);
            self.scroll_to_task();
        } else {
            self.folds.clear();
            self.artwork.suspend(cx);
            self.sources.clear();
        }
    }

    fn changed(&mut self, event: &EventView<DownloadTasksChanged>, cx: &mut Context<'_, Self>) {
        if event.payload().revision() > self.revision {
            self.refresh(cx);
        }
    }

    fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        let (revision, tasks) = self.center.snapshot();
        self.apply(revision, tasks, cx);
    }

    fn apply(&mut self, revision: u64, tasks: Vec<TaskSnapshot>, cx: &mut Context<'_, Self>) {
        (self.revision, self.tasks) = (revision, tasks);
        self.featured = summary::featured(&self.tasks, self.featured);
        if !self.running() {
            self.sampler = None;
            self.task_speeds.clear();
            self.speed = 0.;
        } else if self.sampler.is_none() {
            self.start_sampler(cx);
        }
        self.refresh_sources();
        cx.notify();
    }

    fn start_sampler(&mut self, cx: &mut Context<'_, Self>) {
        self.sampled = (Instant::now(), self.center.bytes_received());
        let executor = cx.background_executor().clone();
        self.sampler =
            Some(cx.spawn(async move |view, cx| Self::sample_until_idle(executor, view, cx).await));
    }

    fn running(&self) -> bool {
        self.tasks
            .iter()
            .any(|task| task.state() == TaskState::Running)
    }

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

    fn show_tasks(&mut self, task: Option<TaskId>, cx: &mut Context<'_, Self>) {
        self.history = task.is_none() && self.unfinished().next().is_none();
        self.pending_scroll = task;
        if self.visible {
            self.refresh_sources();
            self.scroll_to_task();
        }
        cx.emit(PageRequest::Tasks);
        cx.notify();
    }

    fn scroll_to_task(&mut self) {
        let index = self
            .pending_scroll
            .take()
            .and_then(|id| self.tasks.iter().position(|task| task.id() == id));
        let offset = usize::from(self.sources_open && !self.sources.is_empty());
        self.scroll.scroll_to_item(index.map_or(0, |i| i + offset));
    }

    fn cancel_task(&mut self, id: TaskId, cx: &mut Context<'_, Self>) {
        self.center.cancel(id);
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
        let bytes = self.center.bytes_received();
        let elapsed = now.duration_since(self.sampled.0).as_secs_f64();
        let (revision, tasks) = self.center.snapshot();
        self.measure_tasks(&tasks, elapsed);
        self.speed = rate(self.sampled.1, bytes, elapsed);
        self.sampled = (now, bytes);
        self.apply(revision, tasks, cx);
        self.sampler.is_some()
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
}

impl Render for DownloadsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let layout = PageLayout::new(window, cx);
        let muted = cx.theme().muted_foreground;
        let sweep = if !self.history && self.tasks.iter().any(summary::has_sweep) {
            artwork::sweep_phase(window, cx)
        } else {
            None
        };
        let cards: Vec<_> = self
            .tasks
            .iter()
            .filter(|task| !self.history || task.state().is_finished())
            .cloned()
            .map(|task| {
                let id = task.id();
                let mut actions = self.actions(&task, cx);
                let collapsed = self.fold_control(&task, &mut actions, cx);
                let expansion = axlauncher_ui::motion::swap_progress(
                    axlauncher_ui::ElementId::Name(format!("download-fold-{}", task.id()).into()),
                    !collapsed,
                    window,
                    cx,
                );
                let artwork = self.artwork.load(&task, expansion, window, cx);
                TaskCard {
                    task,
                    speed: self.task_speed(id),
                    actions,
                    artwork,
                    expansion,
                    sweep,
                }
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
                    .when(self.sources_open && !self.sources.is_empty(), |page| {
                        page.child(sources::section(&self.sources, cx))
                    })
                    .when(cards.is_empty(), |page| {
                        page.child(
                            Label::new(tr(cx, "downloads.empty"))
                                .id("downloads-empty")
                                .text_color(muted),
                        )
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
        .label(tr(cx, label))
        .on_click(move |_, _, cx| {
            if let Some(panel) = panel.upgrade() {
                panel.update(cx, |_, cx| cx.emit(action));
            }
        })
}

fn cancel_button(id: TaskId, panel: WeakEntity<DownloadsPanel>, cx: &App) -> Button {
    Button::new("cancel")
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
