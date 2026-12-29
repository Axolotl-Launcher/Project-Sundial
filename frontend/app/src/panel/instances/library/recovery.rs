// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve crash guide actions against the current instance before navigating.

use super::super::crash_dialog::{self, Action, Attempt, Handler};
use super::super::{InstanceId, LaunchBlock, RootView, loader_kind, loader_label};
use super::settings::FirstSection;
use crate::i18n::tr;
use axlauncher_core::desktop::instance_queries::{FolderLocation, InstanceFolder};
use axlauncher_ui::{Context, NotificationType, Window, WindowExt, quiet_toast};
use std::path::Path;
use std::rc::Rc;

impl RootView {
    pub(in crate::panel) fn has_crash_report(&self, directory: &Path) -> bool {
        self.launches
            .get(directory)
            .is_some_and(|record| record.guide.is_some())
    }

    pub(in crate::panel) fn show_crash_report(
        &self,
        directory: &Path,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(record) = self.launches.get(directory) else {
            return;
        };
        let Some(attempt) = &record.guide else {
            return;
        };
        let version = &record.version;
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
        let action = self.guide_actions(directory, attempt, cx);
        crash_dialog::open(attempt, label, record.status.clone(), action, window, cx);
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
        let Some(attempt) = self
            .launches
            .get(path)
            .and_then(|record| record.guide.as_ref())
        else {
            return false;
        };
        if Some(entry.id()) != id || !attempt.same_attempt(original) {
            return false;
        }
        if matches!(action, Action::Mods | Action::Worlds) && entry.content_instance().is_none() {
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
            Action::Java => self.instance_settings_at(path, FirstSection::Java, window, cx),
            Action::Mods => self.review_content(path, None, window, cx),
            Action::Worlds => self.review_content(path, Some(InstanceFolder::Worlds), window, cx),
        }
    }

    fn review_content(
        &mut self,
        path: &Path,
        folder: Option<InstanceFolder>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.select_instance(path.to_owned(), cx);
        let Some(entry) = self
            .instances
            .selected()
            .filter(|entry| entry.location().directory() == path)
        else {
            return;
        };
        let id = entry.id();
        let folder = folder.map(|folder| FolderLocation::new(entry, folder));
        if folder.is_none() {
            self.content_index
                .update(cx, |panel, cx| panel.review_mods(window, cx));
        }
        window.close_dialog(cx);
        self.select_section(folder, window, cx);
        self.show_instance_content(id, window, cx);
    }
}
