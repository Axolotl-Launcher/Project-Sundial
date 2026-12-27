// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Version selection, preview, and progress for a whole-instance upgrade.

use std::path::PathBuf;

use axlauncher_core::desktop::{
    content::ContentInstance,
    data::GameSelection,
    events::DesktopEvents,
    installation::{
        DesktopInstanceUpgrade, InstanceUpgradeMode, InstanceUpgradePlan, InstanceUpgradeProgress,
    },
    instance_model::Instance,
    settings::{DownloadOptions, SettingsSnapshot},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, AsyncWindowContext, Button, Context, Disableable, DismissEvent, ElementId, Entity,
    EventEmitter, FocusHandle, Focusable, InputState, NotificationType, Sizable, Task, WeakEntity,
    Window, WindowExt, quiet_toast,
};
use futures::{StreamExt, channel::mpsc};

use crate::i18n::{interpolate, tr};
use crate::panel::profile_creation::ProfileCreation;

use super::RootView;

mod destination;
mod overview;
mod review;
mod view;

impl RootView {
    pub(super) fn instance_upgrade_button(
        &self,
        entry: &Instance,
        cx: &Context<'_, Self>,
    ) -> Option<Button> {
        let paths = self.paths.clone()?;
        let directory = entry.location().directory();
        let button = Button::new(ElementId::Name(
            format!("upgrade:{}", directory.display()).into(),
        ))
        .label(tr(cx, "upgrade.title"))
        .small()
        .debug_selector(|| "instance-upgrade-open".into());
        if entry.pack_link().is_some() {
            return Some(button.disabled(true).tooltip(tr(cx, "upgrade.linked")));
        }
        let Some((game, source)) =
            DesktopInstanceUpgrade::source_game(entry).zip(entry.content_instance())
        else {
            return Some(button.disabled(true).tooltip(tr(cx, "upgrade.unavailable")));
        };
        let name = entry.name().to_owned();
        let id = entry.id();
        Some(
            button
                .when(entry.location().minecraft_isolated().is_some(), |button| {
                    button.tooltip(tr(cx, "upgrade.minecraft-copy-description"))
                })
                .disabled(self.instance_files_busy(directory))
                .on_click(cx.listener(move |view, _, window, cx| {
                    let options = SettingsSnapshot::download_options(view.settings.as_ref());
                    let editor = new_editor(
                        DesktopInstanceUpgrade::new(paths.clone(), &view.events),
                        source.clone(),
                        name.clone(),
                        &game,
                        (options, view.events.clone()),
                        window,
                        cx,
                    );
                    view.show_workflow(super::Workflow::Upgrade(id, editor), window, cx);
                })),
        )
    }
}

fn new_editor(
    service: DesktopInstanceUpgrade,
    source: ContentInstance,
    name: String,
    game: &GameSelection,
    (options, events): (DownloadOptions, DesktopEvents),
    window: &mut Window,
    cx: &mut App,
) -> Entity<UpgradeEditor> {
    let copy_name = interpolate(tr(cx, "instances.upgrade.copy-name"), &[("name", &name)]);
    let backup_name = interpolate(tr(cx, "instances.upgrade.backup-name"), &[("name", &name)]);
    let form = cx.new(|cx| {
        let mut form = ProfileCreation::new(true, options.clone(), events, window, cx);
        form.configure_upgrade(game, window, cx);
        form
    });
    let copy_name = cx.new(|cx| InputState::new(window, cx).default_value(copy_name));
    cx.new(|cx| {
        cx.observe(&form, |_, _, cx| cx.notify()).detach();
        cx.observe(&copy_name, |_, _, cx| cx.notify()).detach();
        UpgradeEditor {
            service,
            source,
            options,
            form,
            backup_name,
            copy_name,
            original: name,
            focus: cx.focus_handle(),
            current: game.clone(),
            phase: Phase::Choose(None),
            in_place: false,
        }
    })
}

impl EventEmitter<DismissEvent> for UpgradeEditor {}
impl Focusable for UpgradeEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

pub(in crate::panel) struct UpgradeEditor {
    service: DesktopInstanceUpgrade,
    source: ContentInstance,
    options: DownloadOptions,
    form: Entity<ProfileCreation>,
    original: String,
    focus: axlauncher_ui::FocusHandle,
    current: GameSelection,
    copy_name: Entity<InputState>,
    backup_name: String,
    in_place: bool,
    phase: Phase,
}

enum Phase {
    Choose(Option<String>),
    Planning(GameSelection),
    Review {
        review: Entity<review::ModReview>,
        target: GameSelection,
        confirm: bool,
    },
    Applying {
        stage: InstanceUpgradeProgress,
        target: GameSelection,
    },
    Complete {
        path: PathBuf,
        target: GameSelection,
    },
}

impl UpgradeEditor {
    fn selected_game(&self, cx: &App) -> Option<GameSelection> {
        let game = self.form.read(cx).game_selection(cx)?;
        let valid = axlauncher_core::desktop::instances::is_version_id(game.minecraft());
        let changed =
            self.current.minecraft() != game.minecraft() || self.current.loader() != game.loader();
        (valid && changed).then_some(game)
    }

    fn preview(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = match &self.phase {
            Phase::Choose(_) => self.selected_game(cx),
            Phase::Review {
                target,
                confirm: false,
                ..
            } => Some(target.clone()),
            _ => None,
        };
        let Some(game) = target else { return };
        self.focus.focus(window, cx);
        self.phase = Phase::Planning(game.clone());
        let service = self.service.clone();
        let source = self.source.clone();
        let task = cx.background_spawn(async move { service.preview_upgrade(source, game) });
        cx.spawn_in(window, async move |view, cx| {
            Self::finish_preview(view, cx, task.await)
        })
        .detach();
        cx.notify();
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Phase::Review {
            review,
            target,
            confirm: true,
        } = &self.phase
        else {
            return;
        };
        let Some(name) = self.output_name(cx) else {
            return;
        };
        self.focus.focus(window, cx);
        let plan = review.read(cx).plan();
        self.phase = Phase::Applying {
            stage: InstanceUpgradeProgress::Copying,
            target: target.clone(),
        };
        let (progress, updates) = mpsc::unbounded();
        let service = self.service.clone();
        let options = self.options.clone();
        let mode = if self.in_place {
            InstanceUpgradeMode::InPlace {
                backup_name: self.backup_name.clone(),
            }
        } else {
            InstanceUpgradeMode::Copy
        };
        let task = cx.background_spawn(async move {
            run_upgrade(service, &plan, name, mode, options, progress)
        });
        cx.spawn_in(window, async move |view, cx| {
            Self::watch_upgrade(view, cx, updates, task).await
        })
        .detach();
        cx.notify();
    }

    fn finish_preview(
        view: WeakEntity<UpgradeEditor>,
        cx: &mut AsyncWindowContext,
        result: Result<InstanceUpgradePlan, String>,
    ) {
        if let Err(error) = view.update_in(cx, |view, _, cx| {
            view.accept_preview(result, cx);
            cx.notify();
        }) {
            tracing::debug!(%error, "upgrade preview page closed");
        }
    }

    fn accept_preview(
        &mut self,
        result: Result<InstanceUpgradePlan, String>,
        cx: &mut Context<'_, Self>,
    ) {
        let Phase::Planning(target) = &self.phase else {
            return;
        };
        self.phase = match result {
            Ok(plan) => Phase::Review {
                review: cx.new(|_| review::ModReview::new(plan)),
                target: target.clone(),
                confirm: false,
            },
            Err(error) => Phase::Choose(Some(error)),
        }
    }

    async fn watch_upgrade(
        view: WeakEntity<UpgradeEditor>,
        cx: &mut AsyncWindowContext,
        mut updates: mpsc::UnboundedReceiver<InstanceUpgradeProgress>,
        task: Task<Result<PathBuf, String>>,
    ) {
        while let Some(stage) = updates.next().await
            && Self::update_progress(&view, cx, stage)
        {}
        let result = task.await;
        if view.upgrade().is_none() {
            Self::report_background(result, cx);
            return;
        }
        if let Err(error) = view.update_in(cx, |view, _, cx| {
            view.finish_upgrade(result);
            cx.notify();
        }) {
            tracing::debug!(%error, "instance upgrade page closed");
        }
    }

    fn report_background(result: Result<PathBuf, String>, cx: &mut AsyncWindowContext) {
        if let Err(error) = cx.update(|window, cx| {
            let (tone, message) = match result {
                Ok(path) => (
                    NotificationType::Success,
                    format!("{} · {}", tr(cx, "upgrade.finished"), path.display()),
                ),
                Err(error) => (NotificationType::Error, error),
            };
            window.push_notification(quiet_toast(tone, message, cx), cx);
        }) {
            tracing::debug!(%error,"Upgrade window closed");
        }
    }

    fn update_progress(
        view: &WeakEntity<UpgradeEditor>,
        cx: &mut AsyncWindowContext,
        stage: InstanceUpgradeProgress,
    ) -> bool {
        view.update_in(cx, |view, _, cx| {
            view.progress(stage);
            cx.notify();
        })
        .is_ok()
    }

    fn progress(&mut self, next: InstanceUpgradeProgress) {
        if let Phase::Applying { stage, .. } = &mut self.phase {
            *stage = next;
        }
    }

    fn finish_upgrade(&mut self, result: Result<PathBuf, String>) {
        let Phase::Applying { target, .. } = &self.phase else {
            return;
        };
        self.phase = match result {
            Ok(path) => Phase::Complete {
                path,
                target: target.clone(),
            },
            Err(error) => Phase::Choose(Some(error)),
        };
    }

    fn next(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Phase::Review { confirm, .. } = &mut self.phase {
            self.focus.focus(window, cx);
            *confirm = true;
            cx.notify();
        }
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus.focus(window, cx);
        match &mut self.phase {
            Phase::Review { confirm, .. } if *confirm => *confirm = false,
            Phase::Review { .. } => self.phase = Phase::Choose(None),
            _ => return,
        }
        cx.notify();
    }
}

fn run_upgrade(
    service: DesktopInstanceUpgrade,
    plan: &InstanceUpgradePlan,
    name: String,
    mode: InstanceUpgradeMode,
    options: DownloadOptions,
    progress: mpsc::UnboundedSender<InstanceUpgradeProgress>,
) -> Result<PathBuf, String> {
    service.upgrade(plan, name, mode, options, |stage| {
        if progress.unbounded_send(stage).is_err() {
            tracing::debug!("upgrade progress receiver closed");
        }
    })
}
