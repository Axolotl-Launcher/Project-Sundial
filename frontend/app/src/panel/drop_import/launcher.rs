// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use axlauncher_core::desktop::{
    bootstrap::DataRoot,
    settings::{SettingsCommandError, SettingsRequest},
};
use axlauncher_ui::{ConfirmationKind, Context, Window, open_quiet_confirmation};

use crate::i18n::{interpolate, tr};
use crate::panel::RootView;

impl RootView {
    pub(super) fn review_launcher(
        &mut self,
        data: DataRoot,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(path) = path else {
            self.show_operation_error(tr(cx, "drop.launcher-missing"));
            return;
        };
        if self
            .settings
            .as_ref()
            .is_some_and(|settings| settings.minecraft_roots().any(|root| root.path() == path))
        {
            self.show_instances(window, cx);
            self.show_operation_success(tr(cx, "drop.launcher-registered").into());
            return;
        }
        if self.settings_readonly() {
            self.show_operation_error(tr(cx, "instances.create.directory-unavailable"));
            return;
        }
        let view = cx.entity().downgrade();
        let title = tr(cx, "drop.launcher-title");
        let description = interpolate(
            tr(cx, "drop.launcher-review"),
            &[("path", &path.display().to_string())],
        );
        let actions = (tr(cx, "modpacks.cancel"), tr(cx, "drop.start"));
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Standard,
            title,
            description,
            actions,
            move |window, cx| {
                let path = path.clone();
                view.update(cx, |v, cx| v.import_launcher(&data, path, window, cx))
                    .unwrap_or_else(|_| tracing::debug!("Launcher import view closed"));
            },
        );
    }

    fn import_launcher(
        &mut self,
        data: &DataRoot,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self
            .paths
            .as_ref()
            .is_some_and(|root| root.same_content_scope(data))
        {
            self.show_operation_error(tr(cx, "content-index.instance-changed"));
            return;
        }
        let Some(client) = self
            .settings_client
            .as_ref()
            .filter(|_| !self.settings_readonly() && !self.root_editing)
        else {
            self.show_operation_error(tr(cx, "drop.launcher-failed"));
            return;
        };
        self.root_editing = true;
        self.submit_settings(
            "settings.minecraft-roots",
            client.submit(SettingsRequest::ImportMinecraftRoot(path)),
            Self::finish_launcher_import,
            window,
            cx,
        );
        cx.notify();
    }

    fn finish_launcher_import(
        &mut self,
        result: Result<(), SettingsCommandError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.root_editing = false;
        match result {
            Ok(()) => {
                self.show_instances(window, cx);
                self.show_operation_success(tr(cx, "drop.launcher-added").into());
            }
            Err(_) => self.show_operation_error(tr(cx, "drop.launcher-failed")),
        }
        cx.notify();
    }
}
