// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use crate::i18n::tr;
use axlauncher_core::desktop::settings::{NavigationEdit, NavigationPosition, SettingsRequest};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Context, DesignIcon, Disableable, Div, NavigationLayout, QuietSwitch, Window, library,
};

impl RootView {
    fn update_navigation(
        &mut self,
        edit: NavigationEdit,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let mut next = self.navigation_preferences;
        match edit {
            NavigationEdit::ShowLabels(value) => next.show_labels = value,
            NavigationEdit::Position(value) => next.position = value,
        }
        self.autosave(
            next,
            SettingsRequest::Navigation(edit),
            |s| &mut s.navigation,
            window,
            cx,
        );
    }

    pub(super) fn navigation_controls(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        let preferences = self.navigation_preferences;
        let position = self.navigation_choices(read_only, cx);
        let label = tr(cx, "settings.navigation.labels");
        let labels = QuietSwitch::new("navigation-labels", label, preferences.show_labels)
            .hide_label()
            .disabled(read_only)
            .on_change(cx.listener(|view, enabled, window, cx| {
                view.update_navigation(NavigationEdit::ShowLabels(*enabled), window, cx);
            }));
        library::settings_group_with_actions(
            tr(cx, "settings.navigation.title"),
            DesignIcon::PanelLeft,
            Some(position),
            cx,
        )
        .child(library::preference_row(label, labels, cx))
    }

    fn navigation_choices(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        Self::appearance_choices(
            self.navigation_preferences.position,
            [
                (
                    NavigationPosition::Left,
                    "settings.navigation.left",
                    library::AppearancePreview::Navigation(NavigationLayout::Sidebar),
                ),
                (
                    NavigationPosition::Top,
                    "settings.navigation.top",
                    library::AppearancePreview::Navigation(NavigationLayout::TitleBar),
                ),
            ],
            read_only,
            |view, position, window, cx| {
                view.update_navigation(NavigationEdit::Position(position), window, cx);
            },
            cx,
        )
    }
}
