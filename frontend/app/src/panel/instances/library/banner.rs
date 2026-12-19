// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared instance artwork, launch controls and directory shortcuts.
use super::{Instance, RootView};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, DesignIcon, Div, FontWeight, IntoElement, Window, div, h_flex, library,
    px, v_flex,
};

impl RootView {
    /// The instance's cover filling its container.
    pub(in crate::panel) fn instance_cover(
        &self,
        entry: &Instance,
        window: &mut Window,
        cx: &mut axlauncher_ui::App,
    ) -> AnyElement {
        self.library.art.cover(entry, window, cx)
    }

    /// The instance's icon tile, or its initials when it has no icon.
    pub(in crate::panel) fn instance_icon(
        &self,
        entry: &Instance,
        large: bool,
        window: &mut Window,
        cx: &mut axlauncher_ui::App,
    ) -> Div {
        self.library.art.instance_badge(entry, large, window, cx)
    }

    pub(in crate::panel) fn cover_credit(
        &self,
        entry: &Instance,
        cx: &axlauncher_ui::App,
    ) -> Option<AnyElement> {
        let (art, url) = self.library.art.credit(entry)?;
        let mut text = format!("{}  ·  {}", tr(cx, "home.cover"), art.title);
        if let Some(author) = &art.author {
            text.push_str("  ·  ");
            text.push_str(author);
        }
        Some(
            library::button("cover-credit", library::Tone::Plain, cx)
                .label(text)
                .max_w(px(420.))
                .icon(DesignIcon::ArrowUpRight)
                .on_click(move |_, _, cx| cx.open_url(&url))
                .into_any_element(),
        )
    }
    pub(in crate::panel) fn instance_banner(
        &self,
        entry: &Instance,
        compact: bool,
        more: AnyElement,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let short = window.viewport_size().height < px(760.);
        let (cover, badge) = self.library.art.instance_art(entry, true, window, cx);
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
        let path = entry.location().directory().to_owned();
        let folder = path.clone();
        let open = library::icon_button(
            "instance-detail-folder",
            DesignIcon::Folder,
            tr(cx, "library.folder"),
            cx,
        )
        .on_click(
            cx.listener(move |view, _, window, cx| view.open_instance_folder(&folder, window, cx)),
        );
        let settings = library::icon_button(
            "instance-detail-settings",
            DesignIcon::Settings,
            tr(cx, "navigation.settings"),
            cx,
        )
        .on_click(
            cx.listener(move |view, _, window, cx| view.open_instance_settings(&path, window, cx)),
        );
        h_flex()
            .gap_2()
            .flex_shrink_0()
            .child(self.library_play(entry, true, cx))
            .child(open)
            .child(settings)
            .child(more)
    }
}
