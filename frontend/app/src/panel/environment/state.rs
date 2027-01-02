// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::AccentPreferences;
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

const RECENT_ACCENT_LIMIT: usize = 6;
pub(super) const PRESETS: [(&str, [u8; 3]); 8] = [
    ("settings.accent.pink", [218, 37, 118]),
    ("settings.accent.violet", [137, 84, 217]),
    ("settings.accent.indigo", [89, 101, 216]),
    ("settings.accent.blue", [22, 116, 209]),
    ("settings.accent.teal", [0, 135, 127]),
    ("settings.accent.green", [40, 132, 72]),
    ("settings.accent.orange", [196, 91, 24]),
    ("settings.accent.red", [209, 61, 80]),
];

pub(super) fn custom(value: [u8; 3]) -> bool {
    !PRESETS.iter().any(|(_, color)| *color == value)
}

pub(super) fn remember(recent: &mut Vec<[u8; 3]>, color: [u8; 3]) {
    if !custom(color) {
        return;
    }
    recent.retain(|&entry| entry != color);
    recent.insert(0, color);
    recent.truncate(RECENT_ACCENT_LIMIT);
}

impl super::RootView {
    pub(super) fn remember_accent(&mut self, saved: AccentPreferences) {
        if self
            .settings
            .as_ref()
            .is_some_and(|before| before.accent().rgb != saved.rgb)
        {
            remember(&mut self.recent_accents, saved.rgb);
        }
    }
}
