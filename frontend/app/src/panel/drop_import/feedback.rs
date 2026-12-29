// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use crate::i18n::{interpolate, tr};
use axlauncher_ui::App;

impl RootView {
    pub(super) fn finish_drop(
        &mut self,
        report: axlauncher_core::desktop::content::LocalReport,
        label: &str,
        cx: &App,
    ) {
        let count = report.installed().to_string();
        let skipped = report.skipped();
        if let Some(first) = skipped.first() {
            self.show_operation_error(interpolate(
                tr(cx, "drop.partial"),
                &[
                    ("count", &count),
                    ("instance", label),
                    ("skipped", &skipped.len().to_string()),
                    ("name", first),
                ],
            ));
        } else {
            self.show_operation_success(interpolate(
                tr(cx, "drop.success"),
                &[("count", &count), ("instance", label)],
            ));
        }
    }

    pub(super) fn show_skipped(&mut self, skipped: Vec<String>, cx: &App) {
        if let Some(first) = skipped.first() {
            self.show_operation_error(interpolate(
                tr(cx, "drop.unknown"),
                &[("count", &skipped.len().to_string()), ("name", first)],
            ));
        }
    }
}
