// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve crash guide actions against the current instance before navigating.

use super::super::crash_dialog::{self, Action, Attempt, Handler};
use super::super::{InstanceId, LaunchBlock, RootView, loader_kind, loader_label};
use crate::i18n::tr;
use axlauncher_ui::{Context, NotificationType, Window, WindowExt, quiet_toast};
use std::path::Path;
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
        crash_dialog::open(attempt, label, reason, action, window, cx);
    }

    fn guide_actions(
        &self,
        directory: &Path,
        attempt: &Attempt,
        cx: &Context<'_, Self>,
    ) -> Handler {
        let id = self.instances.find(directory).map(|entry| entry.id());
        let path = directory.to_owned();
        let attempt = attempt.clone();
        let root = cx.weak_entity();
        Rc::new(move |action, window, cx| {
            let target = (path.as_path(), id, &attempt);
            Self::update_root(&root, cx, |v, cx| v.recover(target, action, window, cx))
        })
    }

    fn recovery_available(
        &self,
        path: &Path,
        id: Option<InstanceId>,
        original: &Attempt,
        action: Action,
        cx: &Context<'_, Self>,
    ) -> bool {
        let Some(entry) = self.instances.find(path) else {
            return false;
        };
        let Some(attempt) = self.crash_reports.get(path) else {
            return false;
        };
        if Some(entry.id()) != id || !attempt.same_attempt(original) {
            return false;
        }
        match self.launch_block(entry, cx) {
            Some(LaunchBlock::Busy) => false,
            Some(LaunchBlock::MissingVersion) => !matches!(action, Action::Retry),
            None => true,
        }
    }

    fn recover(
        &mut self,
        (path, id, attempt): (&Path, Option<InstanceId>, &Attempt),
        action: Action,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.recovery_available(path, id, attempt, action, cx) {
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
                self.launch(path, window, cx);
            }
            Action::Settings => self.open_instance_settings(path, window, cx),
            Action::Mods => {
                window.close_dialog(cx);
                self.open_tile(path, false, window, cx);
            }
        }
    }
}
