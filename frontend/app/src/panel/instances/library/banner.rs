// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared instance artwork, launch controls and directory shortcuts.
use super::{Instance, RootView};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Button, Context, DesignIcon, Div, FontWeight, Window, div, h_flex,
    library::{self, Tone, button},
    px, v_flex,
};

impl RootView {
    pub(in crate::panel) fn instance_banner(
        &self,
        entry: &Instance,
        compact: bool,
        more: AnyElement,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let short = window.viewport_size().height < px(760.);
        let (cover, badge) = self.instance_art(entry, true, window, cx);
        let name = entry.name().to_owned();
        let title = div()
            .absolute()
            .bottom(px(11.))
            .left(px(116.))
            .right(px(14.))
            .truncate()
            .font_weight(FontWeight::BOLD)
            .text_size(px(22.))
            .text_color(library::banner_text())
            .child(name);
        let info = h_flex()
            .min_w_0()
            .flex_1()
            .gap_4()
            .child(Self::version_line(entry, cx))
            .when(!compact, |row| row.child(Self::time_line(entry, cx)));
        v_flex()
            .relative()
            .w_full()
            .p(px(5.))
            .rounded(px(18.))
            .bg(library::surface(cx))
            .child(cover.h(px(if short { 82. } else { 126. })).child(title))
            .child(
                h_flex()
                    .h(px(62.))
                    .pl(px(116.))
                    .pr_3()
                    .gap_2()
                    .child(info)
                    .child(self.detail_actions(entry, more, cx)),
            )
            .child(badge.absolute().left(px(20.)).bottom(px(21.)))
    }
    fn detail_actions(&self, entry: &Instance, more: AnyElement, cx: &Context<'_, Self>) -> Div {
        use axlauncher_core::desktop::instance_queries::InstanceFolder;
        let path = entry.location().directory().to_owned();
        let folder = path.clone();
        let open = button("instance-detail-folder", Tone::Subtle, cx)
            .icon(DesignIcon::Folder)
            .tooltip(tr(cx, "library.folder"))
            .accessibility_label(tr(cx, "library.folder"))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.open_instance_folder(&folder, InstanceFolder::Files, window, cx)
            }));
        let settings = button("instance-detail-settings", Tone::Subtle, cx)
            .icon(DesignIcon::Settings)
            .tooltip(tr(cx, "navigation.settings"))
            .accessibility_label(tr(cx, "navigation.settings"))
            .on_click(
                cx.listener(move |view, _, _, cx| view.toggle_instance_tools(path.clone(), cx)),
            );
        h_flex()
            .gap_2()
            .flex_shrink_0()
            .child(self.library_play(entry, true, cx))
            .child(open)
            .child(settings)
            .child(more)
    }

    pub(in crate::panel) fn detail_sections(
        &self,
        entry: &Instance,
        compact: bool,
        cx: &Context<'_, Self>,
    ) -> Div {
        use axlauncher_core::desktop::instance_queries::InstanceFolder;
        let path = entry.location().directory();
        let selected = !self.tools_open(entry);
        let mut row = h_flex().gap_1().w_full().child(
            button(
                "instance-detail-content",
                if selected { Tone::Subtle } else { Tone::Plain },
                cx,
            )
            .icon(DesignIcon::Box)
            .label(tr(cx, "instances.content"))
            .toggled(selected)
            .on_click(cx.listener(move |view, _, _, cx| view.close_instance_tools(cx))),
        );
        for (folder, icon, key) in [
            (InstanceFolder::Files, DesignIcon::Folder, "library.files"),
            (InstanceFolder::Worlds, DesignIcon::Globe, "library.worlds"),
            (
                InstanceFolder::Screenshots,
                DesignIcon::Image,
                "library.screenshots",
            ),
            (InstanceFolder::Logs, DesignIcon::ScrollText, "library.logs"),
        ] {
            let item = button(key, Tone::Plain, cx)
                .when(compact, |b| b.px_2())
                .icon(icon)
                .label(tr(cx, key));
            row = row.child(Self::folder_action(item, path.to_owned(), folder, cx));
        }
        row
    }

    fn folder_action(
        item: Button,
        path: std::path::PathBuf,
        folder: axlauncher_core::desktop::instance_queries::InstanceFolder,
        cx: &Context<'_, Self>,
    ) -> Button {
        item.on_click(cx.listener(move |view, _, window, cx| {
            view.open_instance_folder(&path, folder, window, cx)
        }))
    }
}
