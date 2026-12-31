// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use crate::i18n::tr;
use axlauncher_core::desktop::settings::{NavigationPosition, NavigationPreferences};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Context, DesignIcon, Disableable, Div, NavigationLayout, QuietSwitch, Window, div,
    library, settings_reveal, v_flex,
};

impl RootView {
    fn update_navigation(
        &mut self,
        edit: impl FnOnce(&mut NavigationPreferences),
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let mut next = self.navigation_preferences;
        edit(&mut next);
        self.autosave(next, |s| &mut s.navigation, window, cx);
    }

    pub(super) fn navigation_controls(
        &self,
        read_only: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let preferences = self.navigation_preferences;
        let top = preferences.position == NavigationPosition::Top;
        let position = self.navigation_choices(read_only, cx);
        let label = tr(cx, "settings.navigation.labels");
        let labels = QuietSwitch::new("navigation-labels", label, preferences.show_labels)
            .hide_label()
            .disabled(read_only)
            .on_change(cx.listener(|view, enabled, window, cx| {
                view.update_navigation(|nav| nav.show_labels = *enabled, window, cx);
            }));
        let mut rows = v_flex()
            .child(position.pb_3())
            .child(library::preference_row(label, labels, cx));
        if let Some(reveal) = settings_reveal("navigation-row", top, window, cx) {
            rows = rows.child(reveal(self.separate_row_control(read_only || !top, cx)));
        }
        library::settings_group(
            tr(cx, "settings.navigation.title"),
            DesignIcon::PanelLeft,
            cx,
        )
        .pb_2()
        .child(rows)
    }

    fn navigation_choices(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        super::appearance_choices(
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
                view.update_navigation(|nav| nav.position = position, window, cx);
            },
            cx,
        )
    }

    fn separate_row_control(&self, disabled: bool, cx: &Context<'_, Self>) -> Div {
        let title = tr(cx, "settings.navigation.separate");
        let switch = QuietSwitch::new(
            "navigation-separate",
            title,
            self.navigation_preferences.separate_row,
        )
        .hide_label()
        .disabled(disabled)
        .on_change(cx.listener(|view, enabled, window, cx| {
            view.update_navigation(|nav| nav.separate_row = *enabled, window, cx);
        }));
        let copy = v_flex().gap_1().child(title).child(
            div()
                .text_xs()
                .whitespace_normal()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "settings.navigation.separate-description")),
        );
        library::preference_row(copy, switch, cx)
    }
}
