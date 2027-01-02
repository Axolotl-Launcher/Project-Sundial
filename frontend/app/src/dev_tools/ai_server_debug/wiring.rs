// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_ui::{AppContext, Context, Entity, Window};

use super::super::RootView;
use super::AiServerDebug;
use crate::Loaded;

impl RootView {
    pub(in crate::panel) fn new_ai_server_debug(
        loaded: &Loaded,
        events: &DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<AiServerDebug> {
        let options = SettingsSnapshot::download_options(loaded.settings.as_ref());
        let debug = cx.new(|cx| {
            AiServerDebug::new(loaded.paths.clone(), options, events.clone(), window, cx)
        });
        debug.update(cx, |debug, cx| debug.reload_catalog(cx));
        debug
    }
}
