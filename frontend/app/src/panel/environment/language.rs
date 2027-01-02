// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::{LauncherLanguage, SettingsRequest};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Context, Entity, IndexPath, IntoElement, SelectEvent, SelectItem, SelectState,
    SharedString, Window, compact_select, rems,
};

use crate::i18n::{language, tr};

use super::super::RootView;

#[derive(Clone, Copy)]
pub(in crate::panel) struct LanguageOption(LauncherLanguage);

impl SelectItem for LanguageOption {
    type Value = LauncherLanguage;

    fn title(&self) -> SharedString {
        match self.0 {
            LauncherLanguage::English => "English",
            LauncherLanguage::SimplifiedChinese => "简体中文",
        }
        .into()
    }

    fn value(&self) -> &LauncherLanguage {
        &self.0
    }
}

const OPTIONS: [LanguageOption; 2] = [
    LanguageOption(LauncherLanguage::English),
    LanguageOption(LauncherLanguage::SimplifiedChinese),
];

pub(in crate::panel) type LanguagePicker = Entity<SelectState<Vec<LanguageOption>>>;

impl RootView {
    pub(in crate::panel) fn new_language_picker(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> LanguagePicker {
        let index = OPTIONS.iter().position(|option| option.0 == language(cx));
        let picker =
            cx.new(|cx| SelectState::new(OPTIONS.to_vec(), index.map(IndexPath::new), window, cx));
        cx.subscribe_in(&picker, window, Self::launcher_language_confirmed)
            .detach();
        picker
    }

    fn launcher_language_confirmed(
        &mut self,
        _: &LanguagePicker,
        event: &SelectEvent<Vec<LanguageOption>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let SelectEvent::Confirm(Some(selected)) = event else {
            return;
        };
        self.autosave(
            *selected,
            SettingsRequest::LauncherLanguage(*selected),
            |s| &mut s.language,
            window,
            cx,
        );
    }

    pub(in crate::panel) fn render_language_picker(&self, cx: &App) -> impl IntoElement + use<> {
        let label = tr(cx, "settings.launcher-language.label");
        axlauncher_ui::library::preference_row(
            label,
            compact_select(&self.language_picker, self.appearance_readonly(), cx)
                .id("launcher-language")
                .accessibility_label(label)
                .w_48()
                .menu_width(rems(12.)),
            cx,
        )
    }
}
