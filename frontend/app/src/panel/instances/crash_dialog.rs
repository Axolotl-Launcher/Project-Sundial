// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::i18n::tr;
use axlauncher_core::desktop::launching::{CrashKind, GameTermination, StartupFailure};
use axlauncher_core::desktop::{DesktopRuntime, diagnostics};
use axlauncher_core::desktop::{
    events::EventScope,
    launching::{LaunchFailureKind, LaunchOutcome},
};
use axlauncher_ui::{App, Button, ElementId, Global, Window, compact_secondary_button};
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

#[derive(Clone, Copy)]
pub(super) enum Action {
    Retry,
    Settings,
    Mods,
}

pub(super) type Handler = Rc<dyn Fn(Action, &mut Window, &mut App)>;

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

    pub(super) fn same_attempt(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.completed, &other.completed)
    }

    fn report(&self) -> Option<std::sync::Arc<diagnostics::RunReport>> {
        self.scope.and_then(diagnostics::report)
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

pub(super) fn open(
    attempt: &Attempt,
    label: String,
    reason: String,
    action: Handler,
    window: &mut Window,
    cx: &mut App,
) {
    let guide = Guide {
        label,
        reason,
        action,
        attempt: attempt.clone(),
        report: attempt.report(),
    };
    view::open(guide, window, cx);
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
