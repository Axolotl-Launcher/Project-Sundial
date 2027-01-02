// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::i18n::{interpolate, tr};
use crate::launches::Launch;
use axlauncher_core::desktop::{DesktopRuntime, diagnostics};
use axlauncher_core::desktop::{
    events::EventScope,
    launching::{LaunchFailureKind, LaunchOutcome},
};
use axlauncher_ui::kit::base::{Transition, TransitionId, transition};
use axlauncher_ui::{
    ActiveTheme, App, Button, ElementId, Global, Window, compact_secondary_button, motion,
};
use std::path::Path;
use std::rc::Rc;

mod actions;
mod logs;
#[cfg(feature = "dev-tools")]
pub(in crate::panel) mod preview;
mod share;
mod steps;
mod view;

const SPLIT_WIDTH: axlauncher_ui::Pixels = axlauncher_ui::px(852.);

fn possible_cause(title_key: &'static str, cx: &App) -> String {
    interpolate(
        tr(cx, "crash.possible-cause"),
        &[("title", tr(cx, title_key))],
    )
}

fn transition_progress(
    id: impl Into<TransitionId>,
    active: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    transition(
        id,
        f32::from(active),
        Transition::new(motion::SWAP_DURATION)
            .easing(cx.theme().motion_tokens().easing_move.clone()),
        window,
        cx,
    )
}

pub(crate) struct LogShareRuntime(pub(crate) DesktopRuntime);

impl Global for LogShareRuntime {}

fn log_share_runtime(cx: &App) -> DesktopRuntime {
    cx.global::<LogShareRuntime>().0.clone()
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Retry,
    Settings,
    Java,
    Mods,
    Worlds,
}

pub(super) type Handler = Rc<dyn Fn(Action, &mut Window, &mut App)>;

#[derive(Clone)]
pub(in crate::panel) struct Attempt {
    scope: Option<EventScope>,
    outcome: LaunchOutcome,
    identity: Rc<()>,
}

impl Attempt {
    pub(in crate::panel) fn new(scope: Option<EventScope>, outcome: LaunchOutcome) -> Self {
        Self {
            scope,
            outcome,
            identity: Rc::new(()),
        }
    }

    pub(super) fn same_attempt(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.identity, &other.identity)
    }

    fn report(&self) -> Option<std::sync::Arc<diagnostics::RunReport>> {
        self.scope.and_then(diagnostics::report)
    }

    fn startup(&self) -> bool {
        !matches!(self.outcome, LaunchOutcome::Crashed(_))
    }

    fn needs_install(&self) -> bool {
        matches!(
            self.outcome,
            LaunchOutcome::Failed(LaunchFailureKind::NeedsInstall)
        )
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
    status: Launch,
    action: Handler,
    window: &mut Window,
    cx: &mut App,
) {
    let guide = Guide {
        label,
        status,
        action: Some(action),
        attempt: attempt.clone(),
        report: attempt.report(),
    };
    view::open(guide, window, cx);
}

struct Guide {
    label: String,
    status: Launch,
    attempt: Attempt,
    action: Option<Handler>,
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
    .tooltip(tr(cx, "crash.reopen"))
    .on_click(move |_, window, cx| action(window, cx))
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/instances/crash_dialog.rs"]
mod tests;
