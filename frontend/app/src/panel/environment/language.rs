// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Context, Entity, IndexPath, IntoElement, SelectEvent, SelectItem, SelectState,
    SharedString, Window, compact_select, rems,
};

use crate::i18n::{language, set_language, tr};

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
        self.autosave(*selected, |s| &mut s.language, window, cx);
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

    pub(in crate::panel) fn apply_launcher_language(
        &mut self,
        selected: LauncherLanguage,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.sync_language_picker(selected, window, cx);
        if language(cx) == selected {
            return;
        }
        set_language(selected, cx);
        self.settings_search.update(cx, |input, cx| {
            input.set_placeholder(tr(cx, "settings.search"), window, cx);
        });
        self.download_sources.refresh_language(window, cx);
        self.refresh_library_language(window, cx);
        self.screenshots
            .update(cx, |gallery, cx| gallery.refresh_language(window, cx));
        self.content_index
            .update(cx, |panel, cx| panel.refresh_language(window, cx));
        self.profile_creation.update(cx, |form, cx| {
            form.refresh_language(window, cx);
        });
        self.discover
            .update(cx, |view, cx| view.refresh_kind_picker(window, cx));
        self.lab
            .update(cx, |lab, cx| lab.refresh_language(window, cx));
    }

    fn sync_language_picker(&self, selected: LauncherLanguage, window: &mut Window, cx: &mut App) {
        if self.language_picker.read(cx).selected_value() == Some(&selected) {
            return;
        }
        self.language_picker.update(cx, |picker, cx| {
            picker.set_selected_value(&selected, window, cx);
            cx.notify();
        });
    }
}
