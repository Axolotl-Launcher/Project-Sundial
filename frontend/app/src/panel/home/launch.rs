// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The launch button's states, shared by the first section and the pinned bar.

use crate::event_subscriptions::subscribe_event;
use axlauncher_core::desktop::{
    installation::{InstallOutcome, InstallRequest, InstallTarget, InstallTerminal},
    launching::quick,
    settings::SettingsSnapshot,
};
use std::path::{Path, PathBuf};

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Button, ButtonVariants, Context, DesignIcon, Disableable, primary_button, px,
};

use crate::i18n::tr;
use crate::launches::Launch;
use crate::panel::instances::{InstanceOperation, LaunchBlock};

use super::RootView;

/// What the launch button offers for the current instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Ready,
    MissingVersion,
    /// The instance's files are being changed by another operation.
    Busy,
    Install,
    RetryInstall,
    Installing,
    Starting,
    Running,
    Stopping,
    /// The last attempt failed; the button starts another.
    Retry,
}

impl Phase {
    pub(super) fn of(launch: Option<&Launch>, blocked: Option<LaunchBlock>) -> Self {
        match (launch, blocked) {
            (Some(Launch::Installing), _) => Self::Installing,
            (Some(Launch::Starting), _) => Self::Starting,
            (Some(Launch::Ready { .. } | Launch::SlowStart { .. }), _) => Self::Running,
            (Some(Launch::Stopping), _) => Self::Stopping,
            (_, Some(LaunchBlock::Busy)) => Self::Busy,
            (_, Some(LaunchBlock::MissingVersion)) => Self::MissingVersion,
            (
                Some(
                    Launch::StartupFailed { .. }
                    | Launch::Crashed { .. }
                    | Launch::JavaRequired { .. }
                    | Launch::Failed(_),
                ),
                _,
            ) => Self::Retry,
            _ => Self::Ready,
        }
    }

    fn button(self, shape: Shape, cx: &App) -> Button {
        let button = match self {
            Self::Running | Self::Stopping => Button::new(shape.id).danger(),
            _ => primary_button(shape.id, false, cx),
        };
        let hero = shape.id == HERO.id;
        let label = tr(cx, self.label());
        let icon = match self {
            Self::Running | Self::Stopping => DesignIcon::Square,
            Self::Retry | Self::RetryInstall => DesignIcon::RotateCcw,
            Self::Install => DesignIcon::Download,
            _ => DesignIcon::Play,
        };
        (shape.style)(button)
            .debug_selector(move || shape.id.into())
            .icon(icon)
            .accessibility_label(label)
            .when(!hero, |b| b.label(label))
            .when(hero, |b| {
                b.child(
                    axlauncher_ui::div()
                        .text_size(px(17.))
                        .line_height(px(24.))
                        .font_weight(axlauncher_ui::FontWeight::BOLD)
                        .child(label),
                )
            })
            .loading(self.waiting())
            .disabled(self.waiting() || self == Self::MissingVersion)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Install => "home.install",
            Self::RetryInstall => "home.launch.retry",
            Self::Ready => "home.launch",
            Self::MissingVersion => "instances.no-version",
            Self::Busy => "home.launch.busy",
            Self::Installing => "home.launch.installing",
            Self::Starting => "launch.starting",
            Self::Running => "launch.stop",
            Self::Stopping => "launch.stopping",
            Self::Retry => "home.launch.retry",
        }
    }

    fn waiting(self) -> bool {
        matches!(
            self,
            Self::Busy | Self::Installing | Self::Starting | Self::Stopping
        )
    }
}

/// The button's size in the first section and in the pinned bar.
#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub(super) id: &'static str,
    style: fn(Button) -> Button,
}

pub(super) const HERO: Shape = Shape {
    id: "home-play",
    style: |button| super::hero_button(button).min_w(px(164.)),
};

pub(super) const PINNED: Shape = Shape {
    id: "home-play-pinned",
    style: |button| button.h(px(40.)).min_w(px(150.)).rounded(px(13.)),
};

impl RootView {
    pub(super) fn home_phase(&self, instance: &Instance, cx: &Context<'_, Self>) -> Phase {
        let directory = instance.location().directory();
        let launch = self.launches.get(directory).map(|record| &record.status);
        if self
            .instance_operations
            .is(directory, InstanceOperation::Install)
        {
            return Phase::Installing;
        }
        let phase = Phase::of(launch, self.launch_block(instance, cx));
        if phase != Phase::Ready || !quick::needs_install(instance) {
            return phase;
        }
        if self.home.failed_installs.contains(directory) {
            Phase::RetryInstall
        } else {
            Phase::Install
        }
    }

    /// Builds the launch button for `instance` in the given shape.
    pub(super) fn home_launch_button(
        &self,
        instance: &Instance,
        shape: Shape,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let phase = self.home_phase(instance, cx);
        let directory: PathBuf = instance.location().directory().to_owned();
        phase
            .button(shape, cx)
            .on_click(cx.listener(move |view, _, window, cx| match phase {
                Phase::Install | Phase::RetryInstall => view.install_home(&directory, cx),
                Phase::Running => view.stop(&directory, cx),
                Phase::Ready | Phase::Retry => view.launch(&directory, window, cx),
                Phase::MissingVersion
                | Phase::Busy
                | Phase::Installing
                | Phase::Starting
                | Phase::Stopping => (),
            }))
            .into_any_element()
    }
}

/// The primary action offered when no instance can be launched.
pub(super) fn empty_action(id: &'static str, label: &'static str, cx: &App) -> Button {
    super::dock_button(primary_button(id, false, cx))
        .min_w(px(152.))
        .label(tr(cx, label))
}

impl RootView {
    fn install_home(&mut self, path: &Path, cx: &mut Context<'_, Self>) {
        if !self.instances.is_selected(path) || self.instance_files_busy(path) {
            return;
        }
        let Some(instance) = self.instances.find(path).cloned() else {
            return;
        };
        let Some((data, target)) = self
            .paths
            .as_ref()
            .zip(InstallTarget::for_profile(&instance))
        else {
            self.show_operation_error(tr(cx, "instances.create.loader.unsupported"));
            cx.notify();
            return;
        };
        let options = SettingsSnapshot::download_options(self.settings.as_ref());
        let request = match InstallRequest::for_root(data, target, options, &self.events) {
            Ok(r) => r,
            Err(error) => {
                self.show_operation_error(error.to_string());
                cx.notify();
                return;
            }
        };
        let (watch, mut terminal) =
            subscribe_event::<InstallTerminal>(&self.events, request.terminal_id(), "home-install");
        self.instance_operations
            .begin(path.to_owned(), InstanceOperation::Install);
        let path = path.to_owned();
        let worker = cx.background_spawn(async move { request.install_profile(&instance) });
        cx.spawn(async move |view, cx| {
            let _watch = watch;
            let event = terminal.recv().await;
            let result = worker.await;
            let ready = event.is_some_and(|e| e.payload().outcome() == InstallOutcome::Ready);
            view.update(cx, |root, cx| root.home_installed(path, ready, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Home closed"));
        })
        .detach();
        cx.notify();
    }
    fn home_installed(
        &mut self,
        path: PathBuf,
        ready: bool,
        result: Result<String, String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.instance_operations
            .finish(&path, InstanceOperation::Install);
        if ready {
            self.home.failed_installs.remove(&path);
        } else {
            self.home.failed_installs.insert(path);
        }
        if let Err(error) = result {
            self.show_operation_error(error);
        }
        cx.notify();
    }
}
#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/launch.rs"]
mod tests;
