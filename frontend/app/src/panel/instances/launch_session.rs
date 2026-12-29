// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Operation-scoped launch subscriptions and instance launch state.

use std::path::Path;

use axlauncher_core::desktop::events::EventView;
use axlauncher_core::desktop::launching::{
    LaunchFailureKind, LaunchOutcome, LaunchState, LaunchTerminal,
};
use axlauncher_ui::{AnyWindowHandle, AppContext, AsyncApp, Context, WeakEntity};

use crate::launches::{self, Launch};

use super::{LaunchRecord, RootView, crash_dialog::Attempt};

impl RootView {
    pub(in crate::panel) fn stop(&mut self, directory: &Path, cx: &mut Context<'_, Self>) {
        if let Some(control) = self.launch_controls.get(directory) {
            control.stop();
        }
        if let Some(record) = self.launches.get(directory) {
            let version = record.version.clone();
            self.set_launch(directory, &version, Launch::Stopping, None, cx);
        }
    }

    /// Follows a started launch until it settles, reporting as the row expects.
    pub(in crate::panel) async fn watch_launch(
        launch: launches::LaunchTask,
        view: WeakEntity<Self>,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) {
        let launches::LaunchTask {
            control: _,
            directory,
            version,
            mut updates,
            terminal: (_terminal_registration, mut terminal),
        } = launch;
        loop {
            tokio::select! {
                changed = updates.changed() => {
                    if !changed {
                        return;
                    }
                    let Some(event) = updates.latest() else {
                        continue;
                    };
                    let launch = launch_status(event.payload());
                    if view
                        .update(cx, |view, cx| {
                            view.set_launch(&directory, &version, launch, None, cx)
                        })
                        .is_err()
                    {
                        return;
                    }
                }
                event = terminal.recv() => {
                    let Some(event) = event else {
                        return;
                    };
                    let latest = updates.try_latest().map(|event| launch_status(event.payload()));
                    Self::finish_watch(&view, (&directory, &version), event, latest, window, cx);
                    return;
                }
            }
        }
    }

    fn apply_launch_terminal(
        &mut self,
        directory: &Path,
        version: &str,
        terminal: axlauncher_core::desktop::events::EventView<LaunchTerminal>,
        latest: Option<Launch>,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(latest) = latest {
            self.set_launch(directory, version, latest, None, cx);
        }
        self.launch_controls.remove(directory);
        if let Some(entry) = self.instances.find(directory) {
            let root = self.root_for(entry);
            self.instances.invalidate_root(&root);
            self.check_instance_directories(cx);
        }
        let outcome = terminal.payload().outcome();
        let guide =
            needs_guide(outcome).then(|| Attempt::new(Some(terminal.payload().attempt()), outcome));
        let launch = match outcome {
            LaunchOutcome::Stopped => Launch::Stopped,
            LaunchOutcome::StartupFailed(kind) => Launch::StartupFailed {
                kind,
                exit: terminal.payload().exit(),
            },
            LaunchOutcome::Crashed(kind) => Launch::Crashed {
                kind,
                exit: terminal.payload().exit(),
            },
            LaunchOutcome::Exited => Launch::Exited,
            LaunchOutcome::Canceled => Launch::Canceled,
            LaunchOutcome::Failed(LaunchFailureKind::JavaRequired(required)) => {
                Launch::JavaRequired {
                    major: required,
                    reason: terminal.payload().reason().map(str::to_owned),
                }
            }
            LaunchOutcome::Failed(_) => Launch::Failed(
                terminal
                    .payload()
                    .reason()
                    .unwrap_or(crate::i18n::tr(cx, "launch.failed"))
                    .to_owned(),
            ),
        };
        self.set_launch(
            directory,
            terminal.payload().installed_version().unwrap_or(version),
            launch,
            guide,
            cx,
        );
    }

    pub(in crate::panel) fn set_launch(
        &mut self,
        directory: &Path,
        version: &str,
        launch: Launch,
        guide: Option<Attempt>,
        cx: &mut Context<'_, Self>,
    ) {
        let launch = if self
            .launches
            .get(directory)
            .is_some_and(|previous| matches!(previous.status, Launch::Stopping))
            && launch.is_active()
        {
            Launch::Stopping
        } else {
            launch
        };
        #[cfg(feature = "dev-tools")]
        self.activity.record_launch(directory, version, &launch);
        self.launches.insert(
            directory.to_path_buf(),
            LaunchRecord {
                version: version.to_owned(),
                status: launch,
                guide,
            },
        );
        self.sync_content_busy(cx);
        cx.notify();
    }
}

impl RootView {
    fn finish_watch(
        view: &WeakEntity<RootView>,
        instance: (&Path, &str),
        event: EventView<LaunchTerminal>,
        latest: Option<Launch>,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) {
        let (directory, version) = instance;
        let show = needs_guide(event.payload().outcome());
        let applied = view.update(cx, |view, cx| {
            view.apply_launch_terminal(directory, version, event, latest, cx)
        });
        if applied.is_err() || !show {
            return;
        }
        if let Err(error) = cx.update_window(window, |_, window, cx| {
            Self::update_root(view, cx, |v, cx| v.show_crash_report(directory, window, cx));
        }) {
            tracing::debug!(%error, "Launch window closed before the crash report arrived");
        }
    }
}

fn needs_guide(outcome: LaunchOutcome) -> bool {
    matches!(
        outcome,
        LaunchOutcome::StartupFailed(_) | LaunchOutcome::Crashed(_) | LaunchOutcome::Failed(_)
    )
}

fn launch_status(event: &axlauncher_core::desktop::launching::LaunchEvent) -> Launch {
    match event.state {
        LaunchState::Installing => Launch::Installing,
        LaunchState::Running if event.slow_start => Launch::SlowStart {
            window_shown: event.window_shown,
        },
        LaunchState::Requested
        | LaunchState::Prepared
        | LaunchState::Starting
        | LaunchState::Running => Launch::Starting,
        LaunchState::Ready => Launch::Ready {
            window_shown: event.window_shown,
        },
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/instances/launch_session.rs"]
mod tests;
