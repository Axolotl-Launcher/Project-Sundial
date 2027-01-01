// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{ActiveTheme, App, Label};

use crate::i18n::tr;

#[derive(Default)]
pub(in crate::panel) struct EnvironmentFeedback {
    error: Option<String>,
    notice: Option<String>,
}

impl EnvironmentFeedback {
    pub(in crate::panel) fn clear(&mut self) {
        self.error = None;
        self.notice = None;
    }

    pub(in crate::panel) fn render(&self, cx: &App) -> impl Iterator<Item = Label> + use<> {
        [
            self.notice
                .clone()
                .map(|notice| Label::new(notice).text_xs().text_color(cx.theme().success)),
            self.error
                .clone()
                .map(|error| Label::new(error).text_xs().text_color(cx.theme().danger)),
        ]
        .into_iter()
        .flatten()
    }

    pub(super) fn show_error(&mut self, message: impl Into<String>) {
        self.error = Some(message.into());
    }

    pub(super) fn show_saved(&mut self, cx: &App) {
        self.error = None;
        self.notice = Some(tr(cx, "settings.saved").into());
    }
}
