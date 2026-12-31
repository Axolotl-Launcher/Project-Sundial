// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use crate::i18n::tr;
use axlauncher_core::desktop::settings::{NavigationPosition, NavigationPreferences};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Context, DesignIcon, Disableable, Div, NavigationLayout, QuietSwitch, QuietTabs,
    Window, div, library, settings_reveal, v_flex,
};

impl RootView {
    pub(in crate::panel) fn apply_navigation_layout(&self, cx: &mut axlauncher_ui::App) {
        let preferences = self.navigation_preferences;
        let layout = match preferences.position {
            NavigationPosition::Left if preferences.show_labels => NavigationLayout::Sidebar,
            NavigationPosition::Left => NavigationLayout::CompactSidebar,
            NavigationPosition::Top if preferences.separate_row => NavigationLayout::SeparateRow,
            NavigationPosition::Top => NavigationLayout::TitleBar,
        };
        layout.apply(cx);
    }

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
        let select = cx.listener(|view, index: &usize, window, cx| {
            view.update_navigation(
                |nav| nav.position = [NavigationPosition::Left, NavigationPosition::Top][*index],
                window,
                cx,
            );
        });
        let position = QuietTabs::segmented("navigation-position")
            .tab(None, tr(cx, "settings.navigation.left"))
            .tab(None, tr(cx, "settings.navigation.top"))
            .selected_index(usize::from(top))
            .when(!read_only, |tabs| tabs.on_change(select));
        let label = tr(cx, "settings.navigation.labels");
        let labels = QuietSwitch::new("navigation-labels", label, preferences.show_labels)
            .hide_label()
            .disabled(read_only)
            .on_change(cx.listener(|view, enabled, window, cx| {
                view.update_navigation(|nav| nav.show_labels = *enabled, window, cx);
            }));
        let mut rows = v_flex()
            .child(library::settings_row(tr(cx, "settings.navigation.position"), position).pb_2())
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
