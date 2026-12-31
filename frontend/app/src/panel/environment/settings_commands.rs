// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod state;

use axlauncher_core::desktop::settings::{
    LauncherLanguage, MotionPreference, NavigationPreferences, SettingsRequest, SettingsSnapshot,
    ThemeChoice,
};
use axlauncher_ui::{Context, Window};

use super::RootView;
use crate::i18n::tr;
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
        self.theme.latest.is_none()
            && self.navigation.latest.is_none()
            && self.motion.latest.is_none()
            && self.language.latest.is_none()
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
                let Some(saved) = &view.settings else {
                    return;
                };
                let reverted = field(&mut view.appearance_saves).finish(result.is_err(), saved);
                view.sync_appearance(window, cx);
                if reverted {
                    view.show_operation_error(tr(cx, "settings.save-error"));
                }
            },
            window,
            cx,
        );
        cx.notify();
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
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/environment/settings_commands.rs"]
mod tests;
