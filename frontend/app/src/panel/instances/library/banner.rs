// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Instance, RootView};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_queries::InstanceArt;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, Div, FontWeight, Window, div, h_flex, library,
    px, v_flex,
};

impl RootView {
    pub(in crate::panel) fn preload_nearby_art(&self, entries: &[&Instance], index: usize) {
        let (before, after) = entries.split_at(index);
        let nearby = after
            .iter()
            .take(1)
            .chain(before.last())
            .chain(after.iter().skip(1));
        for entry in nearby {
            self.library.art.require(entry, InstanceArt::Cover);
            self.library.art.require(entry, InstanceArt::Icon);
        }
    }

    pub(in crate::panel) fn instance_art_ready(&self, entry: &Instance) -> bool {
        [InstanceArt::Cover, InstanceArt::Icon]
            .into_iter()
            .all(|kind| {
                self.library
                    .art
                    .state(entry, kind)
                    .is_some_and(|state| !state.busy())
            })
    }

    pub(in crate::panel) fn download_cover(
        &self,
        entry: &Instance,
        cx: &axlauncher_ui::App,
    ) -> Div {
        let image = axlauncher_ui::img(self.instance_cover(entry));
        let cover = crate::panel::downloads::artwork::background(image, cx);
        self.track_cover(cover, entry)
    }

    pub(in crate::panel) fn instance_cover_ready(&self, entry: &Instance) -> bool {
        self.library.art.cover_ready(entry)
    }

    pub(in crate::panel) fn instance_cover(&self, entry: &Instance) -> axlauncher_ui::ImageSource {
        self.library.art.cover(entry)
    }

    pub(in crate::panel) fn loading_cover(
        &self,
        entry: &Instance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<(axlauncher_ui::ImageSource, f32)> {
        use axlauncher_ui::kit::base::{Transition, transition};
        let loaded = self.library.art.cover_ready(entry);
        let key = axlauncher_ui::ElementId::Name(
            format!("home-cover:{}", entry.location().directory().display()).into(),
        );
        let amount = transition(
            key,
            f32::from(loaded),
            Transition::new(axlauncher_ui::motion::ENTER_DURATION),
            window,
            cx,
        );
        (loaded && amount < 1. && !axlauncher_ui::mode::reduced_motion(cx))
            .then(|| (super::artwork_cache::Artwork::fallback(entry), 1. - amount))
    }

    pub(in crate::panel) fn track_cover<E: axlauncher_ui::ParentElement>(
        &self,
        tile: E,
        entry: &Instance,
    ) -> E {
        self.library.art.track(tile, entry, InstanceArt::Cover)
    }

    pub(in crate::panel) fn instance_icon(
        &self,
        entry: &Instance,
        large: bool,
        cx: &axlauncher_ui::App,
    ) -> Div {
        self.library.art.instance_badge(entry, large, cx)
    }

    pub(in crate::panel) fn calendar_icon(&self, entry: &Instance, cx: &axlauncher_ui::App) -> Div {
        self.library.art.calendar_icon(entry, cx)
    }

    pub(in crate::panel) fn instance_picker_art(
        owner: axlauncher_ui::WeakEntity<Self>,
        entry: &Instance,
    ) -> impl Fn(&axlauncher_ui::App) -> AnyElement + use<> {
        let tile = super::artwork_cache::Artwork::picker_art(entry);
        move |cx| {
            owner.upgrade().map_or_else(
                || div().into_any_element(),
                |root| tile(&root.read(cx).library.art, cx),
            )
        }
    }

    pub(in crate::panel) fn instance_banner(
        &self,
        entry: &Instance,
        compact: bool,
        more: Option<AnyElement>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let short = window.viewport_size().height < px(760.);
        let (cover, badge) = self.library.art.instance_art(entry, true, cx);
        let name = entry.name().to_owned();
        let title = div()
            .absolute()
            .bottom(px(11.))
            .left(px(116.))
            .right(px(14.))
            .truncate()
            .font_weight(FontWeight::BOLD)
            .text_size(px(22.))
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
            .p(px(6.))
            .rounded(px(20.))
            .bg(cx.theme().background)
            .when(cx.theme().is_dark(), |tile| {
                library::tile_surface(tile, px(20.), cx)
            })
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
    fn detail_actions(
        &self,
        entry: &Instance,
        more: Option<AnyElement>,
        cx: &Context<'_, Self>,
    ) -> Div {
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
            .children(more)
    }
}
