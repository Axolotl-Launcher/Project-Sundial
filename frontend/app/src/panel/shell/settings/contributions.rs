// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{Context, IntoElement, Window, v_flex};

use super::{Page, RootView, Section};
use crate::features::FeatureModule;
use crate::panel::downloads::PageRequest;
use crate::panel::shell::rooms::ManageConnections;

impl RootView {
    pub(in crate::panel) const SETTINGS_FEATURE: FeatureModule<Self> = FeatureModule {
        settings_bodies: [
            Self::render_environment,
            |view, _, cx| view.render_directories(cx),
            |view, _, cx| view.room_connections(cx),
            |view, _, cx| {
                v_flex()
                    .gap_3()
                    .child(view.render_memory(cx))
                    .child(view.java.clone())
                    .into_any_element()
            },
            |view, _, cx| {
                v_flex()
                    .gap_3()
                    .child(view.render_download_limits(cx))
                    .child(view.render_service_sources(cx))
                    .into_any_element()
            },
        ],
        bind: Self::bind_settings_routes,
        apply_commit: Self::apply_settings_commit,
    };

    fn bind_settings_routes(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.subscribe_in(
            &self.rooms,
            window,
            |view, _, _: &ManageConnections, window, cx| {
                view.navigation.return_to_rooms = true;
                view.open_setting(Section::Connections, window, cx);
            },
        )
        .detach();
        cx.subscribe_in(
            &self.downloads,
            window,
            |view, _, request: &PageRequest, window, cx| match request {
                PageRequest::Tasks => view.select_page(Page::Downloads, window, cx),
                PageRequest::Limits => view.open_setting(Section::Network, window, cx),
            },
        )
        .detach();
    }
}
