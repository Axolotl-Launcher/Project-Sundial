// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{
    DownloadTaskKind, DownloadTasksChanged, InstallPurpose, StageKind, StageSnapshot, StageState,
    TaskId, TaskSnapshot,
};
use axlauncher_core::desktop::events::{DesktopEvents, EventScope, EventView};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Button, Context, Disableable, Div, Label, Sizable, h_flex, v_flex,
};

use crate::event_subscriptions::PanelSubscriptions;
use crate::i18n::tr;

use super::super::RootView;

pub(in crate::panel) struct Creating {
    revision: u64,
    tasks: Vec<TaskSnapshot>,
    _subscription: PanelSubscriptions,
}

impl Creating {
    pub(in crate::panel) fn new(events: &DesktopEvents, cx: &mut Context<'_, RootView>) -> Self {
        let mut subscription = PanelSubscriptions::new(EventScope::Downloads);
        subscription.subscribe_latest(
            events,
            "creation-tasks",
            RootView::creation_tasks_changed,
            cx,
        );
        let (revision, tasks) = events.download_center().snapshot();
        Self {
            revision,
            tasks,
            _subscription: subscription,
        }
    }

    pub(super) fn apply(&mut self, revision: u64, tasks: Vec<TaskSnapshot>) {
        self.revision = revision;
        self.tasks = tasks;
    }

    pub(super) fn active(&self) -> impl Iterator<Item = &TaskSnapshot> {
        self.tasks.iter().filter(|task| {
            task.kind()
                == DownloadTaskKind::Install {
                    purpose: InstallPurpose::NewInstance,
                }
                && !task.state().is_finished()
        })
    }
}

impl RootView {
    pub(super) fn creation_tasks_changed(
        &mut self,
        event: &EventView<DownloadTasksChanged>,
        cx: &mut Context<'_, Self>,
    ) {
        if event.payload().revision() <= self.creating.revision {
            return;
        }
        let (revision, tasks) = self.events.download_center().snapshot();
        self.creating.apply(revision, tasks);
        self.sync_creation_names(cx);
        cx.notify();
    }

    pub(in crate::panel) fn sync_creation_names(&mut self, cx: &mut Context<'_, Self>) {
        let mut names: Vec<String> = self
            .instances
            .entries()
            .map(|entry| entry.name().to_owned())
            .collect();
        names.extend(self.creating.active().map(|task| task.label().to_owned()));
        self.profile_creation
            .update(cx, |form, cx| form.configure_names(names, cx));
    }

    fn cancel_creation(&mut self, id: TaskId, cx: &mut Context<'_, Self>) {
        self.events.download_center().cancel(id);
        cx.notify();
    }

    pub(super) fn creating_rows(&self, cx: &mut Context<'_, Self>) -> Option<Div> {
        let rows: Vec<Div> = self
            .creating
            .active()
            .map(|task| self.creating_row(task, cx))
            .collect();
        if rows.is_empty() {
            return None;
        }
        Some(v_flex().w_full().gap_2().children(rows))
    }

    fn creating_row(&self, task: &TaskSnapshot, cx: &mut Context<'_, Self>) -> Div {
        let stage = task
            .stages()
            .iter()
            .copied()
            .find(|stage| stage.state() == StageState::Running);
        let status = match stage {
            Some(stage) => tr(cx, phase_key(stage)).to_string(),
            None if task.cancelling() => tr(cx, "downloads.cancelling").to_string(),
            None => tr(cx, "instances.creating.waiting").to_string(),
        };
        let detail = stage
            .and_then(stage_percent)
            .map(|percent| format!("{percent:.0}%"))
            .unwrap_or_else(|| tr(cx, "instances.creating.title").to_string());
        let cancel = Button::new(axlauncher_ui::ElementId::Name(
            format!("creating-cancel:{}", task.id()).into(),
        ))
        .small()
        .label(tr(cx, "downloads.cancel"))
        .disabled(!task.cancellable())
        .on_click({
            let id = task.id();
            cx.listener(move |view, _, _, cx| view.cancel_creation(id, cx))
        });
        h_flex()
            .w_full()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .items_center()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(Label::new(task.label().to_owned()).text_sm())
                    .child(
                        Label::new(status)
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(Label::new(detail).text_xs())
            .child(cancel)
    }
}

fn stage_percent(stage: StageSnapshot) -> Option<f32> {
    if stage.bytes_expected() > 0 {
        return Some(100. * stage.bytes_received() as f32 / stage.bytes_expected() as f32);
    }
    if stage.files_expected() == 0 {
        return None;
    }
    let processed = stage.files_done().saturating_add(stage.files_failed());
    Some(100. * processed as f32 / stage.files_expected() as f32)
}

fn phase_key(stage: StageSnapshot) -> &'static str {
    match stage.kind() {
        StageKind::ResolvePack => "downloads.phase.resolve-pack",
        StageKind::PackArchive => "downloads.phase.pack-archive",
        StageKind::PackFiles
        | StageKind::ManualFiles
        | StageKind::Overrides
        | StageKind::ContentFiles => "downloads.phase.content",
        StageKind::GameMetadata | StageKind::LoaderInstaller | StageKind::GameFiles => {
            "downloads.phase.game"
        }
        StageKind::JavaRuntime => "downloads.phase.java",
        StageKind::LoaderProcessors => "downloads.phase.verify",
        StageKind::Publish => "downloads.phase.finish",
    }
}
