// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{
    DownloadTaskKind, DownloadTasksChanged, InstallPurpose, StageKind, StageSnapshot, StageState,
    TaskId, TaskSnapshot,
};
use axlauncher_core::desktop::events::{DesktopEvents, EventView};
use axlauncher_core::desktop::installation::{InstallRequest, InstallTarget, InstallTerminal};
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AsyncApp, Button, Context, Disableable, Div, Entity, Label, Sizable, Task,
    WeakEntity, h_flex, v_flex,
};
use tokio::sync::mpsc;

use crate::event_subscriptions::{PanelSubscriptions, subscribe_event};
use crate::i18n::tr;
use crate::panel::profile_creation::{ProfileCreation, ProfileRequested};

use super::super::RootView;

const INSTANCE_INSTALL_STACK_SIZE: usize = 32 * 1024 * 1024;

pub(in crate::panel) struct Creating {
    revision: u64,
    tasks: Vec<TaskSnapshot>,
    _subscription: PanelSubscriptions,
}

impl Creating {
    pub(in crate::panel) fn new(
        revision: u64,
        tasks: Vec<TaskSnapshot>,
        subscription: PanelSubscriptions,
    ) -> Self {
        Self {
            revision,
            tasks,
            _subscription: subscription,
        }
    }

    pub(super) fn accepts(&self, revision: u64) -> bool {
        revision > self.revision
    }

    pub(super) fn refresh(&mut self, events: &DesktopEvents) {
        let (revision, tasks) = events.download_center().snapshot();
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
    pub(in crate::panel) fn creation_tasks_changed(
        &mut self,
        event: &EventView<DownloadTasksChanged>,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.creating.accepts(event.payload().revision()) {
            return;
        }
        self.creating.refresh(&self.events);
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

    pub(in crate::panel) fn create_profile(
        &mut self,
        _: Entity<ProfileCreation>,
        profile: &ProfileRequested,
        cx: &mut Context<'_, Self>,
    ) {
        let Some((data, target)) = self
            .paths
            .as_ref()
            .zip(InstallTarget::for_creation(&profile.game))
        else {
            self.profile_creation
                .update(cx, |form, cx| form.release_name(&profile.name, cx));
            self.show_operation_error(tr(cx, "instances.create.loader.unsupported"));
            cx.notify();
            return;
        };
        let options = SettingsSnapshot::download_options(self.settings.as_ref());
        let request = match InstallRequest::for_root(data, target, options, &self.events) {
            Ok(request) => request
                .with_label(profile.name.clone())
                .with_creation_artwork(profile.artwork.clone())
                .with_companions(profile.companions.clone()),
            Err(error) => {
                self.profile_creation
                    .update(cx, |form, cx| form.release_name(&profile.name, cx));
                self.show_operation_error(error.to_string());
                cx.notify();
                return;
            }
        };
        let (registration, terminal) = subscribe_event::<InstallTerminal>(
            &self.events,
            request.terminal_id(),
            "new-instance-settled",
        );
        let root = profile.root.clone();
        let name = profile.name.clone();
        let input = name.clone();
        let (settled, outcome) = tokio::sync::oneshot::channel();
        let worker = std::thread::Builder::new()
            .name("new-instance".into())
            .stack_size(INSTANCE_INSTALL_STACK_SIZE)
            .spawn(move || {
                let result = match root {
                    Some(root) => request.install_minecraft(&root, &input, drop),
                    None => request.install_new_workspace(&input),
                };
                axlauncher_expected_discard::discard_expected(
                    settled.send(result),
                    axlauncher_expected_discard::DiscardReason::ReceiverGone,
                );
            });
        let task = cx.background_spawn(async move {
            worker.map_err(|error| error.to_string())?;
            outcome
                .await
                .map_err(|_| "The new instance install stopped.".to_owned())?
        });
        cx.spawn(async move |view, cx| {
            let _registration = registration;
            Self::watch_creation(view, cx, &name, terminal, task).await;
        })
        .detach();
        self.sync_creation_names(cx);
    }

    async fn watch_creation(
        view: WeakEntity<Self>,
        cx: &mut AsyncApp,
        name: &str,
        mut terminal: mpsc::Receiver<EventView<InstallTerminal>>,
        mut task: Task<Result<std::path::PathBuf, String>>,
    ) {
        let result = tokio::select! {
            _ = terminal.recv() => task.await,
            result = &mut task => result,
        };
        if let Err(error) = view.update(cx, |view, cx| view.show_creation(name, result, cx)) {
            tracing::debug!(%error, "Installation reply outlived the view");
        }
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
