// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Opens the download dialog for a project while no instance is chosen.

use axlauncher_core::desktop::content_catalog::ProjectSummary;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{AppContext, Context, Window, cart_art, h_flex, open_quiet_dialog, px};

use super::super::Discover;
use super::super::manual_download::ManualDownload;
use super::super::project_icon::icon_image;
use super::super::project_labels::primary_name;
use crate::i18n::{interpolate, tr};

/// Wide enough for the game version and loader side by side, as in the reference.
const DIALOG_WIDTH: axlauncher_ui::Pixels = px(620.);

impl Discover {
    pub(in crate::discover) fn open_download_dialog(
        &self,
        project: &ProjectSummary,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let name = primary_name(project, cx).to_owned();
        let context = (self.events.clone(), self.paths.clone(), self.images.clone());
        let discover = cx.weak_entity();
        let (project, title_name) = (project.clone(), name.clone());
        let icon_url = project.icon_url.clone();
        let images = self.images.clone();
        let body = cx.new(|cx| ManualDownload::new(discover, project, name, context, cx));
        open_quiet_dialog(window, cx, move |surface, window, cx| {
            let icon = icon_image(icon_url.as_deref(), &images, window, cx);
            let title = h_flex()
                .gap_3()
                .child(cart_art(cx).child(icon))
                .child(interpolate(
                    tr(cx, "discover.download-dialog.title"),
                    &[("name", &title_name)],
                ));
            surface.width(DIALOG_WIDTH).title(title).child(body.clone())
        });
    }
}
