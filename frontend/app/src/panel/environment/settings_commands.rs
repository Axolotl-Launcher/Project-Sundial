// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod state;

use axlauncher_core::desktop::settings::{
    LauncherLanguage, MotionPreference, NavigationPosition, NavigationPreferences, SettingsRequest,
    SettingsSnapshot, ThemeChoice,
};
use axlauncher_ui::{App, Context, NavigationLayout, Window};

use super::RootView;
use crate::i18n::{language, set_language, tr};
use crate::palette_for;

pub(in crate::panel) struct AppearanceSaves {
    pub(super) theme: Pending<ThemeChoice>,
    pub(super) navigation: Pending<NavigationPreferences>,
    pub(super) motion: Pending<MotionPreference>,
    pub(super) language: Pending<LauncherLanguage>,
}

#[cfg(test)]
impl AppearanceSaves {
    pub(in crate::panel) fn idle(&self) -> bool {
        self.theme.idle() && self.navigation.idle() && self.motion.idle() && self.language.idle()
    }
}

impl Default for AppearanceSaves {
    fn default() -> Self {
        Self {
            theme: Pending::new(SettingsSnapshot::theme, SettingsRequest::Theme),
            navigation: Pending::new(SettingsSnapshot::navigation, |navigation| {
                SettingsRequest::Environment {
                    theme: None,
                    navigation: Some(navigation),
                    motion_preference: None,
                }
            }),
            motion: Pending::new(
                SettingsSnapshot::motion_preference,
                SettingsRequest::MotionPreference,
            ),
            language: Pending::new(
                SettingsSnapshot::launcher_language,
                SettingsRequest::LauncherLanguage,
            ),
        }
    }
}

pub(super) struct Pending<T> {
    read: fn(&SettingsSnapshot) -> T,
    request: fn(T) -> SettingsRequest,
    latest: Option<T>,
    outstanding: usize,
    failed: bool,
}

impl<T: Copy + Eq + Default> Pending<T> {
    fn new(read: fn(&SettingsSnapshot) -> T, request: fn(T) -> SettingsRequest) -> Self {
        Self {
            read,
            request,
            latest: None,
            outstanding: 0,
            failed: false,
        }
    }

    #[cfg(test)]
    fn idle(&self) -> bool {
        self.latest.is_none()
    }

    fn value(&self, stored: Option<&SettingsSnapshot>) -> T {
        self.latest
            .or_else(|| stored.map(self.read))
            .unwrap_or_default()
    }

    fn begin(&mut self, value: T, stored: &SettingsSnapshot) -> Option<SettingsRequest> {
        if self.value(Some(stored)) == value {
            return None;
        }
        self.latest = Some(value);
        self.outstanding += 1;
        Some((self.request)(value))
    }

    fn finish(&mut self, failed: bool, stored: &SettingsSnapshot) -> bool {
        self.failed |= failed;
        self.outstanding -= 1;
        if self.outstanding != 0 {
            return false;
        }
        let latest = self.latest.take();
        std::mem::take(&mut self.failed) && latest != Some((self.read)(stored))
    }
}

impl RootView {
    pub(super) fn appearance_readonly(&self) -> bool {
        self.settings_readonly() || self.settings_client.is_none()
    }

    pub(super) fn autosave<T: Copy + Eq + Default + 'static>(
        &mut self,
        value: T,
        field: fn(&mut AppearanceSaves) -> &mut Pending<T>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let (Some(client), Some(saved)) = (&self.settings_client, &self.settings) else {
            return;
        };
        if self.settings_readonly() {
            return;
        }
        let Some(request) = field(&mut self.appearance_saves).begin(value, saved) else {
            return;
        };
        let reply = client.submit(request);
        self.sync_appearance(window, cx);
        self.submit_settings(
            "settings.environment",
            reply,
            move |view, result, window, cx| {
                view.finish_autosave(field, result.is_err(), window, cx);
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn finish_autosave<T: Copy + Eq + Default>(
        &mut self,
        field: fn(&mut AppearanceSaves) -> &mut Pending<T>,
        failed: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(saved) = &self.settings else {
            return;
        };
        let reverted = field(&mut self.appearance_saves).finish(failed, saved);
        self.sync_appearance(window, cx);
        if reverted {
            self.show_operation_error(tr(cx, "settings.save-error"));
        }
    }

    fn sync_appearance(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let saved = self.settings.as_ref();
        let pending = &self.appearance_saves;
        let theme = pending.theme.value(saved);
        let navigation = pending.navigation.value(saved);
        let motion = pending.motion.value(saved);
        let language = pending.language.value(saved);
        if self.theme != theme {
            self.theme = theme;
            palette_for(theme).apply(cx);
        }
        if self.navigation_preferences != navigation {
            self.navigation_preferences = navigation;
            self.apply_navigation_layout(cx);
        }
        if self.motion_preference != motion {
            self.motion_preference = motion;
            axlauncher_ui::mode::set_motion_preference(cx, motion);
        }
        self.apply_launcher_language(language, window, cx);
    }

    pub(in crate::panel) fn apply_navigation_layout(&self, cx: &mut App) {
        let preferences = self.navigation_preferences;
        let layout = match preferences.position {
            NavigationPosition::Left if preferences.show_labels => NavigationLayout::Sidebar,
            NavigationPosition::Left => NavigationLayout::CompactSidebar,
            NavigationPosition::Top if preferences.separate_row => NavigationLayout::SeparateRow,
            NavigationPosition::Top => NavigationLayout::TitleBar,
        };
        layout.apply(cx);
    }

    fn apply_launcher_language(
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

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/environment/settings_commands.rs"]
mod tests;
