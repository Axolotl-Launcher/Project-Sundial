// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::{MotionPreference, SettingsRequest, ThemeChoice};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, Disableable, Div, IntoElement, Label, Palette,
    QuietTabs, Window, h_flex, library, v_flex,
};

use crate::i18n::tr;

use super::RootView;

mod accent;
mod language;
mod minecraft_roots;
mod navigation;
mod root_init;
pub(super) mod settings_commands;
mod state;
mod workspace;
pub(super) use language::LanguagePicker;
pub(super) use root_init::RootInit;
pub(super) use state::EnvironmentFeedback;

impl RootView {
    pub(super) fn render_environment(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let read_only = self.appearance_readonly();
        let game = Label::new(tr(cx, "settings.game-language.follow"))
            .id("game-language-follow")
            .text_sm()
            .text_color(cx.theme().muted_foreground);
        let languages = library::settings_group(
            tr(cx, "settings.languages"),
            DesignIcon::Languages,
            cx,
        )
        .child(v_flex().child(self.render_language_picker(cx)).child(
            library::preference_row(tr(cx, "settings.game-language.label"), game, cx),
        ));
        v_flex()
            .id("environment")
            .px_4()
            .w_full()
            .flex_shrink_0()
            .child(self.navigation_controls(read_only, cx).px_0())
            .children(
                [
                    self.theme_controls(read_only, cx),
                    self.motion_settings(read_only, cx),
                    languages,
                ]
                .into_iter()
                .map(|section| {
                    section
                        .px_0()
                        .py_3()
                        .border_t_1()
                        .border_color(cx.theme().input)
                }),
            )
            .into_any_element()
    }

    fn theme_controls(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        use library::AppearancePreview::{System, Theme};

        let themes = Self::appearance_choices(
            self.theme,
            [
                (
                    ThemeChoice::Dark,
                    "settings.theme.dark",
                    Theme(Palette::Dark),
                ),
                (
                    ThemeChoice::Light,
                    "settings.theme.light",
                    Theme(Palette::Light),
                ),
                (ThemeChoice::System, "settings.theme.system", System),
            ],
            read_only,
            |view, choice, window, cx| {
                view.autosave(
                    choice,
                    SettingsRequest::Theme(choice),
                    |s| &mut s.theme,
                    window,
                    cx,
                )
            },
            cx,
        );
        library::settings_group_with_actions(
            tr(cx, "settings.theme"),
            DesignIcon::Palette,
            Some(themes),
            cx,
        )
        .child(self.accent_controls(read_only, cx))
    }

    pub(super) fn render_directories(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let mut body = v_flex().gap_3().flex_shrink_0().w_full();
        if let Some(workspace) = self.workspace_controls(cx) {
            body = body.child(
                library::settings_group(tr(cx, "settings.workspace.label"), DesignIcon::Folder, cx)
                    .child(workspace),
            );
        }
        body.child(self.minecraft_root_controls(self.settings_readonly(), cx))
            .children(self.environment_feedback.render(cx))
            .into_any_element()
    }

    pub(super) fn record_data_root(&mut self) {
        match &self.paths {
            Some(paths) => self
                .activity
                .info(format!("Data root: {}", paths.identity().display())),
            None => self.activity.error("Data root unknown"),
        }
    }

    fn motion_settings(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        let notice = axlauncher_ui::mode::mode_forces_reduced_motion(cx).then(|| {
            h_flex()
                .debug_selector(|| "settings.motion.overridden".into())
                .child(tr(cx, "settings.motion.overridden"))
        });
        library::settings_group_with_actions(
            tr(cx, "settings.motion.label"),
            DesignIcon::Activity,
            Some(self.motion_tabs(read_only, cx)),
            cx,
        )
        .when_some(notice, |group, notice| group.child(notice))
    }

    fn appearance_choices<T: Copy + Eq + 'static, const N: usize>(
        selected: T,
        choices: [(T, &'static str, library::AppearancePreview); N],
        read_only: bool,
        on_select: impl Fn(&mut Self, T, &mut Window, &mut Context<'_, Self>) + Copy + 'static,
        cx: &Context<'_, Self>,
    ) -> Div {
        h_flex()
            .flex_shrink_0()
            .gap_2()
            .children(choices.into_iter().map(|(choice, key, preview)| {
                library::appearance_choice(key, tr(cx, key), preview, selected == choice, cx)
                    .disabled(read_only)
                    .debug_selector(move || key.into())
                    .on_click(
                        cx.listener(move |view, _, window, cx| on_select(view, choice, window, cx)),
                    )
            }))
    }

    fn motion_tabs(&self, read_only: bool, cx: &Context<'_, Self>) -> QuietTabs {
        let options = [
            (MotionPreference::System, "settings.motion.system"),
            (MotionPreference::Reduced, "settings.motion.reduced"),
            (MotionPreference::Standard, "settings.motion.standard"),
        ];
        let mut tabs = QuietTabs::segmented("settings-motion");
        for (index, (preference, key)) in options.into_iter().enumerate() {
            let active = self.motion_preference == preference;
            tabs = tabs
                .tab(None, tr(cx, key))
                .when(active, |tabs| tabs.selected_index(index));
        }
        if read_only {
            return tabs;
        }
        tabs.on_change(cx.listener(move |view, index: &usize, window, cx| {
            let preference = options[*index].0;
            view.autosave(
                preference,
                SettingsRequest::MotionPreference(preference),
                |s| &mut s.motion,
                window,
                cx,
            );
        }))
    }
}
