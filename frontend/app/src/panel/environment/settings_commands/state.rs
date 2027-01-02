// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::events::EventView;
use axlauncher_core::desktop::settings::{SettingsClient, SettingsCommitted, SettingsSnapshot};
use axlauncher_ui::{Context, Window};

use super::super::super::RootView;
use crate::Loaded;

impl RootView {
    pub(in crate::panel) fn apply_settings_commit(
        &mut self,
        commit: Option<&EventView<SettingsCommitted>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(commit) = commit else {
            return;
        };
        let (scope, Some(version)) = (commit.scope(), commit.state_version()) else {
            return;
        };
        if self.settings_client.as_ref().map(SettingsClient::scope) != Some(scope)
            || self
                .last_settings_commit
                .is_some_and(|(_, applied)| version <= applied)
        {
            return;
        }
        let payload = commit.payload();
        let saved = payload.snapshot();
        let workspace_changed = self
            .paths
            .as_ref()
            .is_some_and(|paths| paths.workspace() != payload.paths().workspace());
        let roots_changed = self.settings.as_ref().is_none_or(|previous| {
            previous.minecraft_roots().ne(saved.minecraft_roots())
                || previous.workspace() != saved.workspace()
        });
        if self.paths.is_some() && (workspace_changed || roots_changed) {
            self.last_settings_commit = Some((scope, version));
            self.memory_edits.invalidate();
            self.apply_paths(
                crate::Loaded {
                    paths: Some(payload.paths().clone()),
                    settings: Some(saved.clone()),
                    notice: None,
                },
                self.settings_client.clone(),
                window,
                cx,
            );
            return;
        }
        #[cfg(feature = "dev-tools")]
        if self.settings.as_ref().is_none_or(|snapshot| {
            snapshot.memory() != saved.memory()
                || snapshot.service_sources().fallen_proxy()
                    != saved.service_sources().fallen_proxy()
        }) {
            self.invalidate_inspection();
        }
        self.last_settings_commit = Some((scope, version));
        self.remember_accent(saved.accent());
        self.sync_committed_preferences(saved, window, cx);
    }

    fn sync_committed_preferences(
        &mut self,
        saved: &SettingsSnapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.download_limits
            .sync_commit(self.settings.as_ref(), saved, window, cx);
        if self
            .settings
            .as_ref()
            .is_none_or(|previous| previous.service_sources() != saved.service_sources())
        {
            self.set_settings(Some(saved.clone()), cx);
            self.reload_sources(window, cx);
        } else {
            self.settings = Some(saved.clone());
            cx.notify();
        }
        self.sync_appearance(window, cx);
    }

    fn apply_paths(
        &mut self,
        loaded: Loaded,
        settings_client: Option<SettingsClient>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let previous = self.paths.as_ref();
        let current = loaded.paths.as_ref();
        let same_data = previous.map(DataRoot::identity) == current.map(DataRoot::identity);
        let same_instances = previous.map(DataRoot::profiles) == current.map(DataRoot::profiles);
        let previous_selection = (same_instances || same_data)
            .then(|| self.selected_instance_id())
            .flatten();
        if !same_data {
            self.ui.cancel_pending();
            self.appearance_saves = super::AppearanceSaves::default();
            self.recent_accents.clear();
            self.instance_subscriptions.clear();
            self.last_settings_commit = None;
            self.root_editing = false;
            self.profile_creation
                .update(cx, |form, cx| form.set_directory_editing(false, cx));
        }
        self.paths = loaded.paths;
        self.settings_client = settings_client;
        self.discover
            .update(cx, |view, cx| view.set_paths(self.paths.clone(), cx));
        if !same_data {
            self.bind_account_events(cx);
        }
        self.sync_modpack_root(same_data && same_instances, cx);
        self.set_settings(loaded.settings, cx);
        self.sync_appearance(window, cx);
        self.configure_instance_destinations(window, cx);
        self.bind_instance_events(cx);
        self.accounts
            .update(cx, |accounts, cx| accounts.reload(self.paths.as_ref(), cx));
        self.reload_sources(window, cx);
        self.notice = loaded.notice;
        self.environment_feedback.clear();
        self.java
            .update(cx, |panel, cx| panel.reload(self.paths.clone(), cx));
        let roots = SettingsSnapshot::instance_roots(self.settings.as_ref());
        self.instances.rebind(roots, same_data, same_instances);
        self.finish_loaded(previous_selection, window, cx);
        self.check_instance_directories(cx);
    }

    fn finish_loaded(
        &mut self,
        previous_selection: Option<axlauncher_core::desktop::instance_model::InstanceId>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.content_surface_is_open() {
            self.sync_content_index(window, cx);
        }
        self.sync_content_destinations(cx);
        self.record_loaded_selection(previous_selection);
        #[cfg(feature = "dev-tools")]
        self.invalidate_inspection();

        self.refresh_workspace_input(window, cx);
        self.download_limits
            .sync(self.settings.as_ref(), window, cx);
    }

    fn configure_instance_destinations(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.profile_creation.update(cx, |form, cx| {
            form.configure_roots(self.settings.as_ref(), window, cx)
        });
    }
}
