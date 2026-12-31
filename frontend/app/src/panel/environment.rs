// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::launching::DEFAULT_GAME_LANGUAGE;
use axlauncher_core::desktop::settings::{
    MotionPreference, SettingsCommandError, SettingsRequest, SettingsSnapshot, ThemeChoice,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, DesignIcon, Disableable, Div, Entity, InputEvent, InputState, IntoElement,
    Palette, Window, h_flex, library, v_flex,
};

use crate::i18n::tr;
use crate::palette_for;

use super::RootView;

mod language;
mod minecraft_roots;
mod navigation;
mod root_init;
pub(super) mod settings_commands;
mod state;
mod workspace;
pub(super) use language::LanguagePicker;
pub(super) use root_init::RootInit;
pub(super) use state::{EnvironmentFeedback, GameLanguageField};

pub(super) fn settings_appearance(settings: Option<&SettingsSnapshot>) -> (ThemeChoice, &str) {
    settings.map_or((ThemeChoice::default(), ""), |settings| {
        (settings.theme(), settings.default_game_language())
    })
}

impl RootView {
    pub(super) fn new_game_language_field(
        game_language: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> GameLanguageField {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(DEFAULT_GAME_LANGUAGE)
                .default_value(game_language.to_owned())
        });
        cx.subscribe(&input, Self::game_language_changed).detach();
        GameLanguageField::new(input)
    }

    fn game_language_changed(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.environment_feedback.clear();
            cx.notify();
        }
    }

    pub(super) fn environment_save(&self, cx: &Context<'_, Self>) -> axlauncher_ui::Button {
        let read_only = self.settings_readonly();
        let language = self.game_language.value(cx);
        let save_disabled = read_only
            || self.settings.as_ref().is_some_and(|settings| {
                settings.theme() == self.theme
                    && settings.navigation() == self.navigation_preferences
                    && settings.motion_preference() == self.motion_preference
                    && language.trim() == settings.default_game_language()
            });
        library::button("settings-save", library::Tone::Primary, cx)
            .label(tr(cx, "settings.save"))
            .icon(DesignIcon::Check)
            .disabled(save_disabled)
            .on_click(cx.listener(|view, _, window, cx| view.save_settings(window, cx)))
    }

    pub(super) fn render_environment(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let read_only = self.settings_readonly();
        let mut themes = h_flex().w_full().gap_3();
        for (palette, key) in [
            (Palette::Dark, "settings.theme.dark"),
            (Palette::Light, "settings.theme.light"),
        ] {
            let light = palette == Palette::Light;
            let active = (self.theme == ThemeChoice::Light) == light;
            let option = library::theme_choice(key, tr(cx, key), palette, active, cx)
                .disabled(read_only)
                .debug_selector(move || key.into())
                .on_click(cx.listener(move |view, _, _, cx| view.toggle_theme(light, cx)));
            themes = themes.child(option);
        }
        let game = self.game_language.render(read_only, cx).w_48();
        let motion = self.motion_settings(read_only, cx);
        v_flex()
            .id("environment")
            .gap_3()
            .w_full()
            .flex_shrink_0()
            .child(self.navigation_controls(read_only, window, cx))
            .child(
                library::settings_group(tr(cx, "settings.theme"), DesignIcon::Palette, cx)
                    .child(themes),
            )
            .child(motion)
            .child(
                library::settings_group(tr(cx, "settings.languages"), DesignIcon::Languages, cx)
                    .pb_2()
                    .child(v_flex().child(self.render_language_picker(cx)).child(
                        library::preference_row(tr(cx, "settings.game-language.label"), game, cx),
                    )),
            )
            .into_any_element()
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

    pub(super) fn save_settings(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(service) = self.settings_client.clone() else {
            self.environment_feedback
                .show_error(tr(cx, "settings.data-directory.required"));
            cx.notify();
            return;
        };
        let Some(settings) = self.settings.as_ref() else {
            self.environment_feedback
                .show_error(tr(cx, "settings.load-error"));
            cx.notify();
            return;
        };

        let raw_language = self.game_language.value(cx);
        let language_changed = raw_language.trim() != settings.default_game_language();
        let theme = (settings.theme() != self.theme).then_some(self.theme);
        let navigation = (settings.navigation() != self.navigation_preferences)
            .then_some(self.navigation_preferences);
        let motion_preference = (settings.motion_preference() != self.motion_preference)
            .then_some(self.motion_preference);
        let language = language_changed.then(|| raw_language.to_string());
        self.submit_settings(
            settings_commands::ENVIRONMENT,
            service.submit(SettingsRequest::Environment {
                theme,
                navigation,
                motion_preference,
                default_game_language: language,
            }),
            Self::apply_environment_save,
            window,
            cx,
        );
        cx.notify();
    }

    fn apply_environment_save(
        &mut self,
        result: Result<(), SettingsCommandError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            Ok(()) => {
                let language = self
                    .settings
                    .as_ref()
                    .map_or("", |saved| saved.default_game_language());
                self.game_language
                    .sync_saved(language, language, window, cx);
                self.environment_feedback.show_saved(cx);
                self.activity.success("Saved settings");
            }
            Err(SettingsCommandError::InvalidGameLanguage) => {
                self.environment_feedback.clear();
                self.environment_feedback
                    .show_error(tr(cx, "settings.game-language.invalid"));
            }
            Err(_) => {
                let message = tr(cx, "settings.save-error");
                self.environment_feedback.show_error(message);
                self.activity.error(message);
            }
        }
        cx.notify();
    }

    fn motion_settings(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        let notice = axlauncher_ui::mode::mode_forces_reduced_motion(cx).then(|| {
            h_flex()
                .debug_selector(|| "settings.motion.overridden".into())
                .child(tr(cx, "settings.motion.overridden"))
        });
        library::settings_group(tr(cx, "settings.motion.label"), DesignIcon::Palette, cx)
            .child(library::preference_row(
                tr(cx, "settings.motion.label"),
                self.motion_controls(read_only, cx),
                cx,
            ))
            .when_some(notice, |group, notice| group.child(notice))
    }

    fn motion_controls(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        h_flex().gap_2().children(
            [
                (MotionPreference::System, "settings.motion.system"),
                (MotionPreference::Reduced, "settings.motion.reduced"),
                (MotionPreference::Standard, "settings.motion.standard"),
            ]
            .map(|(preference, key)| self.motion_button(preference, key, read_only, cx)),
        )
    }

    fn motion_button(
        &self,
        preference: MotionPreference,
        key: &'static str,
        read_only: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let tone = if self.motion_preference == preference {
            library::Tone::Primary
        } else {
            library::Tone::Normal
        };
        library::button(key, tone, cx)
            .label(tr(cx, key))
            .debug_selector(move || key.into())
            .disabled(read_only)
            .on_click(
                cx.listener(move |view, _, _, cx| view.select_motion_preference(preference, cx)),
            )
            .into_any_element()
    }

    pub(super) fn select_motion_preference(
        &mut self,
        preference: MotionPreference,
        cx: &mut Context<'_, Self>,
    ) {
        self.motion_preference = preference;
        axlauncher_ui::mode::set_motion_preference(cx, preference);
        self.environment_feedback.clear();
        cx.notify();
    }

    pub(super) fn toggle_theme(&mut self, light: bool, cx: &mut Context<'_, Self>) {
        self.theme = if light {
            ThemeChoice::Light
        } else {
            ThemeChoice::Dark
        };
        palette_for(self.theme).apply(cx);
        self.environment_feedback.clear();
        cx.notify();
    }
}
