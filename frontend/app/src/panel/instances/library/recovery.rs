// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve crash guide actions against the current instance before navigating.

use super::super::crash_dialog::{Action, Attempt, Handler};
use super::super::{InstanceId, LaunchBlock, RootView, loader_kind, loader_label};
use crate::i18n::tr;
use axlauncher_ui::{Context, NotificationType, Window, WindowExt, quiet_toast};
use std::path::{Path, PathBuf};
use std::rc::Rc;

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

        let action = self.guide_actions(directory, attempt, cx);
        attempt.open(label, reason, action, window, cx);
    }

    fn guide_actions(
        &self,
        directory: &Path,
        attempt: &Attempt,
        cx: &Context<'_, Self>,
    ) -> Handler {
        let target = Target {
            id: self.instances.find(directory).map(|entry| entry.id()),
            path: directory.to_owned(),
            attempt: attempt.clone(),
        };
        let root = cx.weak_entity();
        Rc::new(move |action, window, cx| {
            Self::update_root(&root, cx, |view, cx| target.apply(view, action, window, cx))
        })
    }
}

struct Target {
    id: Option<InstanceId>,
    path: PathBuf,
    attempt: Attempt,
}

impl Target {
    fn available(&self, view: &RootView, action: Action, cx: &Context<'_, RootView>) -> bool {
        let Some(entry) = view.instances.find(&self.path) else {
            return false;
        };
        let Some(attempt) = view.crash_reports.get(&self.path) else {
            return false;
        };
        if Some(entry.id()) != self.id || !attempt.same_attempt(&self.attempt) {
            return false;
        }
        match view.launch_block(entry, cx) {
            Some(LaunchBlock::Busy) => false,
            Some(LaunchBlock::MissingVersion) => !matches!(action, Action::Retry),
            None => true,
        }
    }

    fn apply(
        &self,
        view: &mut RootView,
        action: Action,
        window: &mut Window,
        cx: &mut Context<'_, RootView>,
    ) {
        if !self.available(view, action, cx) {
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
                view.launch(&self.path, window, cx);
            }
            Action::Settings => view.open_instance_settings(&self.path, window, cx),
            Action::Mods => {
                window.close_dialog(cx);
                view.open_tile(&self.path, false, window, cx);
            }
        }
    }
}
