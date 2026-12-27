// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Launch button state shared by the desktop's instance views.

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::Context;

use super::RootView;
use axlauncher_ui::Window;
use std::path::Path;

#[derive(Clone, Copy)]
pub(in crate::panel) enum LaunchBlock {
    Busy,
    MissingVersion,
}

impl RootView {
    pub(crate) fn launch(
        &mut self,
        directory: &Path,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.launch_to(directory, None, window, cx);
    }
    pub(in crate::panel) fn launch_to(
        &mut self,
        directory: &Path,
        destination: Option<axlauncher_core::desktop::launching::quick::Destination>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.instance_files_busy(directory) || self.account_selection_pending(cx) {
            return;
        }
        let Some(entry) = self.instances.find(directory) else {
            return;
        };
        if self.java_write_pending(entry, cx) {
            return;
        }
        let Some((name, player)) = self.accounts.read(cx).player() else {
            self.select_instance(directory.to_owned(), cx);
            self.accounts.update(cx, |panel, cx| panel.begin_adding(cx));
            return;
        };
        let Some(job) = self.launch_job(entry, name.to_owned()) else {
            return;
        };
        let job = match destination {
            Some(target) => job.with_destination(target),
            None => job,
        };
        self.start_launch(directory, job, player, window, cx);
    }

    pub(in crate::panel) fn launch_block(
        &self,
        entry: &Instance,
        cx: &Context<'_, Self>,
    ) -> Option<LaunchBlock> {
        if self.instance_files_busy(entry.location().directory())
            || self.account_selection_pending(cx)
            || self.java_write_pending(entry, cx)
        {
            return Some(LaunchBlock::Busy);
        }
        let version = entry
            .game()
            .and_then(|game| game.version().or_else(|| game.base()));
        version.is_none().then_some(LaunchBlock::MissingVersion)
    }
}
