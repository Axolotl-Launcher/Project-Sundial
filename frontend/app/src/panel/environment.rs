// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Data root, paths and settings.

use axlauncher_core::desktop::bootstrap::{
    DataRoot, DataRootError, DataRootRequest, LoadedDataRoot, load_data_root,
};
use axlauncher_core::desktop::launching::DEFAULT_GAME_LANGUAGE;
use axlauncher_core::desktop::settings::{
    SettingsClient, SettingsCommandError, SettingsRequest, SettingsSnapshot, ThemeChoice,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Disableable, ElementId, Entity, Hsla,
    InputEvent, InputState, IntoElement, Label, Window, h_flex, library, v_flex,
};

use crate::i18n::tr;
use crate::ui_scheduler::submit_latest_window_reply;
use crate::{describe_origin, palette_for};

use super::RootView;

mod language;
mod minecraft_roots;
mod root_init;
pub(super) mod settings_commands;
mod state;
mod workspace;
pub(super) use language::LanguagePicker;
pub(super) use root_init::RootInit;
pub(super) use state::{EnvironmentFeedback, GameLanguageField};

fn path_row(index: usize, label: &str, path: &std::path::Path, muted: Hsla) -> AnyElement {
    h_flex()
        .items_start()
        .gap_4()
        .child(
            Label::new(label)
                .id(ElementId::named_usize("environment-label", index))
                .w_32()
                .flex_shrink_0()
                .text_xs()
                .text_color(muted),
        )
        .child(
            Label::new(path.display().to_string())
                .id(ElementId::named_usize("environment-value", index))
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(muted),
        )
        .into_any_element()
}

pub(super) fn settings_appearance(settings: Option<&SettingsSnapshot>) -> (ThemeChoice, &str) {
    settings.map_or((ThemeChoice::default(), ""), |settings| {
        (settings.theme(), settings.default_game_language())
    })
}

fn environment_paths(data: Option<&DataRoot>, muted: Hsla, cx: &App) -> Vec<AnyElement> {
    let Some(summary) = data.map(SettingsClient::data_directory_summary) else {
        return Vec::new();
    };
    [
        (tr(cx, "settings.paths.root"), summary.root()),
        (tr(cx, "settings.workspace.label"), summary.workspace()),
        (tr(cx, "settings.paths.profiles"), summary.profiles()),
        (tr(cx, "settings.paths.game"), summary.game_root()),
        (tr(cx, "settings.paths.versions"), summary.versions()),
        (tr(cx, "settings.paths.libraries"), summary.libraries()),
        (tr(cx, "settings.paths.assets"), summary.assets()),
        (tr(cx, "settings.paths.settings"), summary.settings_file()),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (label, path))| path_row(index, label, path, muted))
    .collect()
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

    pub(super) fn render_environment(&self, cx: &Context<'_, Self>) -> AnyElement {
        let read_only = self.settings_readonly();
        let language = self.game_language.value(cx);
        let save_disabled = read_only
            || self.settings.as_ref().is_some_and(|settings| {
                settings.theme() == self.theme
                    && language.trim() == settings.default_game_language()
            });
        let mut themes = library::track(cx);
        for (light, icon, key) in [
            (false, DesignIcon::Moon, "settings.theme.dark"),
            (true, DesignIcon::Sun, "settings.theme.light"),
        ] {
            let active = (self.theme == ThemeChoice::Light) == light;
            let option = library::choice(key, active, cx)
                .icon(icon)
                .label(tr(cx, key))
                .disabled(read_only)
                .debug_selector(move || key.into())
                .on_click(cx.listener(move |view, _, _, cx| view.toggle_theme(light, cx)));
            themes = themes.child(option);
        }
        let game = self.game_language.render(read_only, cx).w_48();
        let save = library::button("settings-save", library::Tone::Strong, cx)
            .label(tr(cx, "settings.save"))
            .icon(DesignIcon::Check)
            .disabled(save_disabled)
            .on_click(cx.listener(|view, _, window, cx| view.save_settings(window, cx)));
        v_flex()
            .id("environment")
            .gap_3()
            .w_full()
            .flex_shrink_0()
            .child(
                library::settings_group(tr(cx, "settings.appearance"), DesignIcon::Palette, cx)
                    .child(library::settings_row(tr(cx, "settings.theme"), themes)),
            )
            .child(
                library::settings_group(tr(cx, "settings.languages"), DesignIcon::Languages, cx)
                    .child(self.render_language_picker(cx))
                    .child(library::settings_row(
                        tr(cx, "settings.game-language.label"),
                        game,
                    )),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_end()
                    .gap_3()
                    .children(self.environment_feedback.render(cx))
                    .child(save),
            )
            .into_any_element()
    }

    pub(super) fn render_directories(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let paths = environment_paths(self.paths.as_ref(), muted, cx);
        let mut body = v_flex().gap_3().flex_shrink_0().w_full();
        if let Some(workspace) = self.workspace_controls(cx) {
            body = body.child(
                library::settings_group(tr(cx, "settings.workspace.label"), DesignIcon::Folder, cx)
                    .child(workspace),
            );
        }
        body.child(
            library::settings_group(
                tr(cx, "settings.minecraft-roots.title"),
                DesignIcon::Boxes,
                cx,
            )
            .child(self.minecraft_root_controls(self.settings_readonly(), cx)),
        )
        .children(self.environment_feedback.render(cx))
        .child(
            library::settings_group(tr(cx, "settings.paths.title"), DesignIcon::Files, cx)
                .children(paths)
                .child(
                    Label::new(format!("settings.json · {}", self.settings_origin(cx)))
                        .text_xs()
                        .text_color(muted),
                ),
        )
        .into_any_element()
    }

    fn settings_origin(&self, cx: &App) -> String {
        self.settings
            .as_ref()
            .map(|settings| describe_origin(settings.origin(), cx))
            .unwrap_or_else(|| tr(cx, "settings.origin.not-loaded").to_string())
    }

    pub(super) fn reload(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(paths) = self
            .paths
            .clone()
            .or_else(|| self.settings_client.as_ref().map(SettingsClient::data_root))
        else {
            return;
        };
        self.request_data_root(DataRootRequest::Reload(paths), window, cx);
    }

    pub(super) fn record_data_root(&mut self) {
        match &self.paths {
            Some(paths) => self
                .activity
                .info(format!("Data root: {}", paths.identity().display())),
            None => self.activity.error("Data root unknown"),
        }
    }

    fn request_data_root(
        &mut self,
        request: DataRootRequest,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.environment_feedback.clear();
        self.memory_edits.invalidate();
        let reply = load_data_root(&self.events, request.clone());
        submit_latest_window_reply(
            &self.ui,
            "load-data-root",
            reply,
            move |view, result, window, cx| view.finish_data_root(request, result, window, cx),
            window,
            cx,
        );
        cx.notify();
    }

    pub(in crate::panel) fn finish_data_root(
        &mut self,
        request: DataRootRequest,
        result: Result<LoadedDataRoot, DataRootError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                let message = error.to_string();
                self.environment_feedback.show_error(message.clone());
                self.activity.error(message);
                return;
            }
        };
        if !self.apply_loaded(loaded, window, cx) {
            self.request_data_root(request, window, cx);
            return;
        }
        self.activity.info("Reloaded settings and instances");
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
        let language = language_changed.then(|| raw_language.to_string());
        self.submit_settings(
            settings_commands::ENVIRONMENT,
            service.submit(SettingsRequest::Environment {
                theme,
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
            Err(error) => {
                let message = error.to_string();
                self.environment_feedback.show_error(message.clone());
                self.activity
                    .error(format!("Settings save failed: {message}"));
            }
        }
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
