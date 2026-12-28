// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{RootView, loader_kind, loader_label};
use crate::i18n::tr;
use axlauncher_core::desktop::launching::{CrashKind, GameTermination, StartupFailure};
use axlauncher_core::desktop::{DesktopRuntime, diagnostics};
use axlauncher_core::desktop::{
    events::EventScope,
    launching::{LaunchFailureKind, LaunchOutcome},
};
use axlauncher_ui::{App, Button, ElementId, Global, Window, compact_secondary_button};
use axlauncher_ui::{Context, NotificationType, WindowExt, quiet_toast};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

mod actions;
mod logs;
mod share;
mod steps;
mod view;

/// The shared desktop runtime that drives log share requests from dialogs.
pub(crate) struct LogShareRuntime(pub(crate) DesktopRuntime);

impl Global for LogShareRuntime {}

fn log_share_runtime(cx: &App) -> DesktopRuntime {
    cx.global::<LogShareRuntime>().0.clone()
}

impl RootView {
    pub(super) fn has_crash_report(&self, directory: &Path) -> bool {
        self.crash_reports.contains_key(directory)
    }

    pub(in crate::panel) fn show_crash_report(
        &self,
        directory: &Path,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(attempt) = self.crash_reports.get(directory) else {
            return;
        };
        let Some((version, launch)) = self.launches.get(directory) else {
            return;
        };
        let entry = self.instances.find(directory);
        let label = entry.map_or_else(
            || version.clone(),
            |entry| {
                let base = entry.game().and_then(|game| game.base()).unwrap_or(version);
                format!(
                    "{} · {base} · {}",
                    entry.name(),
                    loader_label(loader_kind(entry))
                )
            },
        );
        let reason = launch.message(crate::i18n::language(cx)).into_owned();

        let guide = Guide {
            label,
            reason,
            attempt: attempt.clone(),
            action: self.guide_actions(directory, attempt, cx),
            report: attempt.scope.and_then(diagnostics::report),
        };
        view::open(guide, window, cx);
    }

    fn guide_actions(
        &self,
        directory: &Path,
        attempt: &Attempt,
        cx: &Context<'_, Self>,
    ) -> Handler {
        let id = self.instances.find(directory).map(|entry| entry.id());
        let path = directory.to_owned();
        let progress = attempt.completed.clone();
        let root = cx.weak_entity();
        Rc::new(move |action: Action, window: &mut Window, cx: &mut App| {
            Self::update_root(&root, cx, |view, cx| {
                let current = view.instances.find(&path).filter(|e| Some(e.id()) == id);
                if view
                    .crash_reports
                    .get(&path)
                    .is_none_or(|a| !Rc::ptr_eq(&progress, &a.completed))
                    || current.is_none_or(|e| match view.launch_block(e, cx) {
                        Some(super::LaunchBlock::Busy) => true,
                        Some(super::LaunchBlock::MissingVersion) => matches!(action, Action::Retry),
                        None => false,
                    })
                {
                    window.push_notification(
                        quiet_toast(
                            NotificationType::Error,
                            tr(cx, "crash.unavailable").to_owned(),
                            cx,
                        ),
                        cx,
                    );
                    return;
                }
                match action {
                    Action::Retry => {
                        window.close_dialog(cx);
                        view.launch(&path, window, cx);
                    }
                    Action::Settings => view.open_instance_settings(&path, window, cx),
                    Action::Mods => {
                        window.close_dialog(cx);
                        view.open_tile(&path, false, window, cx);
                    }
                }
            })
        })
    }
}

#[derive(Clone, Copy)]
enum Action {
    Retry,
    Settings,
    Mods,
}

type Handler = Rc<dyn Fn(Action, &mut Window, &mut App)>;

#[derive(Clone)]
pub(in crate::panel) struct Attempt {
    scope: Option<EventScope>,
    outcome: LaunchOutcome,
    completed: Rc<Cell<[bool; 3]>>,
}

impl Attempt {
    pub(in crate::panel) fn new(scope: Option<EventScope>, outcome: LaunchOutcome) -> Self {
        Self {
            scope,
            outcome,
            completed: Rc::new(Cell::new([false; 3])),
        }
    }

    fn startup(&self) -> bool {
        !matches!(self.outcome, LaunchOutcome::Crashed(_))
    }
    fn needs_java(&self) -> bool {
        matches!(
            self.outcome,
            LaunchOutcome::Failed(LaunchFailureKind::JavaRequired(_))
        )
    }
}

struct Guide {
    label: String,
    reason: String,
    attempt: Attempt,
    action: Handler,
    report: Option<std::sync::Arc<diagnostics::RunReport>>,
}

pub(super) fn details_button(
    directory: &Path,
    action: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Button {
    compact_secondary_button(
        ElementId::Name(format!("launch-details:{}", directory.display()).into()),
        false,
        cx,
    )
    .label(tr(cx, "launch.details"))
    .on_click(move |_, window, cx| action(window, cx))
}

fn terminal_title_key(termination: GameTermination) -> &'static str {
    match termination {
        GameTermination::StartupFailed(StartupFailure::SpawnFailed) => "crash.startup.spawn",
        GameTermination::StartupFailed(StartupFailure::JvmInit) => "crash.startup.jvm-init",
        GameTermination::StartupFailed(StartupFailure::CrashedDuringInit) => {
            "crash.startup.crashed-during-init"
        }
        GameTermination::StartupFailed(StartupFailure::ExitedBeforeReady) => {
            "crash.startup.exited-before-ready"
        }
        GameTermination::Crashed(CrashKind::Report) => "crash.runtime.report",
        GameTermination::Crashed(CrashKind::ReportUnsaved) => "crash.runtime.report-unsaved",
        GameTermination::Crashed(CrashKind::Native) => "crash.runtime.native",
        GameTermination::Crashed(CrashKind::AbnormalExit) => "crash.runtime.abnormal-exit",
        GameTermination::Exited | GameTermination::Stopped => "crash.runtime.abnormal-exit",
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/instances/crash_dialog.rs"]
mod tests;
