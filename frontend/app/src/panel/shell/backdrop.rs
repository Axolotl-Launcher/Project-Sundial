// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use axlauncher_ui::{
    Context, Styled, Window, WindowAppearance, WindowBackgroundAppearance, kit, transparent_black,
};

fn shell_backdrop(os: &str, version: Option<&str>) -> WindowBackgroundAppearance {
    match os {
        "macos" => WindowBackgroundAppearance::Blurred,
        "windows" if supports_mica_alt(version) => WindowBackgroundAppearance::MicaAltBackdrop,
        _ => WindowBackgroundAppearance::Opaque,
    }
}

fn supports_mica_alt(version: Option<&str>) -> bool {
    const DWM_SYSTEMBACKDROP_BUILD: u32 = 22621;
    version
        .and_then(|version| version.strip_prefix("10.0."))
        .and_then(|build| build.parse::<u32>().ok())
        .is_some_and(|build| build >= DWM_SYSTEMBACKDROP_BUILD)
}

impl RootView {
    pub(in crate::panel) fn configure_backdrop(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let backdrop = shell_backdrop(
            std::env::consts::OS,
            self.navigation.settings.os_version.as_deref(),
        );
        if backdrop == WindowBackgroundAppearance::Opaque {
            return;
        }
        cx.defer_in(window, move |view, window, cx| {
            view.apply_backdrop(backdrop, window, cx);
        });
    }

    fn apply_backdrop(
        &mut self,
        backdrop: WindowBackgroundAppearance,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(Some(root)) = window.root::<kit::base::Root>() else {
            return;
        };
        window.set_background_appearance(backdrop);
        root.update(cx, |root, _| {
            root.style().background = Some(transparent_black().into());
        });
        self.backdrop = backdrop;
        cx.notify();
    }
}

const CHROME_TINT_RATIO: f32 = 0.7;

pub(super) fn chrome_opacity(
    backdrop: WindowBackgroundAppearance,
    dark_theme: bool,
    appearance: WindowAppearance,
) -> f32 {
    match backdrop {
        WindowBackgroundAppearance::Blurred => return CHROME_TINT_RATIO,
        WindowBackgroundAppearance::MicaAltBackdrop => {}
        _ => return 1.,
    }
    let dark_system = matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    if dark_theme == dark_system {
        0.
    } else {
        CHROME_TINT_RATIO
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/shell/backdrop.rs"]
mod tests;
