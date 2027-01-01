// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, FolderLocation, InstanceFolder, SECTIONS, filters};
use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Div, Window, div, h_flex,
    library::{self, Tone, button},
};
impl Browser {
    fn up(
        parent: FolderLocation,
        cx: &Context<'_, Self>,
    ) -> impl Fn(&axlauncher_ui::ClickEvent, &mut Window, &mut App) + use<> {
        let panel = cx.weak_entity();
        move |_, window, cx| {
            panel
                .update(cx, |panel, cx| panel.navigate(parent.clone(), window, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Directory closed"))
        }
    }
    pub(super) fn toolbar(&self, cx: &Context<'_, Self>) -> Div {
        let back = self
            .location
            .parent()
            .filter(|_| self.location.section() == InstanceFolder::Files)
            .map(|parent| {
                library::icon_button(
                    "browser-parent",
                    DesignIcon::ArrowUp,
                    tr(cx, "browser.parent"),
                    cx,
                )
                .on_click(Self::up(parent, cx))
            });
        let refresh = library::icon_button(
            "browser-refresh",
            DesignIcon::RefreshCw,
            tr(cx, "content-index.refresh"),
            cx,
        )
        .on_click(cx.listener(|panel, _, _, cx| panel.refresh(cx)));
        let open = button("browser-show", Tone::Normal, cx)
            .icon(DesignIcon::FolderOpen)
            .label(tr(cx, "library.folder"))
            .on_click(cx.listener(|panel, _, window, cx| panel.show_folder(window, cx)));
        library::tools(cx)
            .children(back)
            .child(filters::search(&self.input, "browser.search", cx))
            .child(refresh)
            .child(open)
    }

    pub(super) fn summary(&self, cx: &Context<'_, Self>) -> Div {
        let count = interpolate(
            tr(cx, "browser.count"),
            &[("count", &self.visible.len().to_string())],
        );
        let key = SECTIONS
            .iter()
            .find(|(section, _, _)| *section == Some(self.origin))
            .map_or("library.files", |(_, _, key)| *key);
        let folders = self.location.breadcrumbs(tr(cx, key));
        let path = axlauncher_ui::folder_trail(
            "browser-trail",
            folders,
            tr(cx, "navigation.ancestors"),
            cx.listener(|panel, location: &FolderLocation, window, cx| {
                panel.navigate(location.clone(), window, cx)
            }),
            cx,
        );
        h_flex()
            .w_full()
            .gap_2()
            .flex_shrink_0()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(path)
            .child(div().flex_1())
            .children(self.file_actions(cx))
            .child(count)
    }
}
