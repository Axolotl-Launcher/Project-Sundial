// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Home's second section: cards about the player's instances.

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, FontWeight, Icon, Pixels,
    SurfaceLevels, div, h_flex, library, px, v_flex,
};

use crate::i18n::tr;

use super::RootView;
use super::recent::{elapsed, now, version_text};

const CARD_RADIUS: Pixels = px(18.);
const TILE_WIDTH: Pixels = px(174.);
const TILE_HEIGHT: Pixels = px(268.);

impl RootView {
    /// The instances marked as favorites, each with its cover and a launch control.
    pub(super) fn pinned_instances(&self, cx: &mut Context<'_, Self>) -> Div {
        let pinned: Vec<_> = self
            .instances
            .entries()
            .filter(|entry| self.favorite(entry))
            .collect();
        let manage = library::button("home-pinned-manage", library::Tone::Plain, cx)
            .label(tr(cx, "home.pinned.manage"))
            .on_click(cx.listener(|view, _, window, cx| {
                view.show_instances(window, cx);
            }));
        let time = now();
        let tiles: Vec<_> = pinned
            .iter()
            .map(|instance| self.pinned_tile(instance, time, cx))
            .collect();
        let empty = tiles.is_empty();
        card(cx)
            .child(card_heading(
                DesignIcon::Pin,
                tr(cx, "home.pinned.title"),
                manage.into_any_element(),
                cx,
            ))
            .when(empty, |card| {
                card.child(
                    div()
                        .py_6()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(cx, "home.pinned.empty")),
                )
            })
            .child(h_flex().gap_4().flex_wrap().children(tiles))
    }

    fn pinned_tile(
        &self,
        instance: &Instance,
        time: u64,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Stateful<Div> {
        let directory = instance.location().directory().to_owned();
        let current = self.instances.is_selected(&directory);
        let caption = tile_caption(instance, time, cx);
        let play = self
            .library_play(instance, false, cx)
            .min_w(px(36.))
            .size(px(36.))
            .px_0()
            .label("");
        let badge = current_badge(cx);
        let id =
            axlauncher_ui::ElementId::Name(format!("home-pinned:{}", directory.display()).into());
        div()
            .id(id)
            .relative()
            .w(TILE_WIDTH)
            .h(TILE_HEIGHT)
            .flex_shrink_0()
            .rounded(px(14.))
            .overflow_hidden()
            .cursor_pointer()
            .on_click(
                cx.listener(move |view, _, _, cx| view.select_instance(directory.clone(), cx)),
            )
            .bg(SurfaceLevels::current(cx).raised)
            .map(|tile| self.track_cover(tile, instance))
            .when_some(self.instance_cover(instance), |tile, image| {
                tile.text_color(library::banner_text())
                    .child(div().absolute().inset_0().child(image))
                    .child(library::banner_shade())
            })
            .when(current, |tile| tile.child(badge))
            .child(
                h_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .p_3()
                    .gap_2()
                    .items_end()
                    .child(caption)
                    .child(play),
            )
    }
}

/// Name, version and last session, drawn over the tile's cover.
fn tile_caption(instance: &Instance, time: u64, cx: &App) -> Div {
    v_flex()
        .min_w_0()
        .flex_1()
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(instance.name().to_owned()),
        )
        .child(div().text_xs().child(version_text(instance, cx)))
        .child(
            div()
                .text_xs()
                .child(elapsed(instance.play_history().1, time, cx)),
        )
}

/// Marks the tile of the instance Home currently shows.
fn current_badge(cx: &App) -> Div {
    div()
        .absolute()
        .top_2()
        .left_2()
        .px_2()
        .py_0p5()
        .rounded(px(7.))
        .bg(SurfaceLevels::current(cx).card.opacity(0.86))
        .text_color(cx.theme().foreground)
        .text_xs()
        .child(tr(cx, "home.pinned.current"))
}

/// A card on the information section's grid.
pub(super) fn card(cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    v_flex()
        .p_5()
        .gap_4()
        .rounded(CARD_RADIUS)
        .bg(surfaces.card)
        .border_1()
        .border_color(surfaces.border)
}

/// A card's title beside its accent icon, with a trailing control.
pub(super) fn card_heading(
    icon: DesignIcon,
    title: &'static str,
    trailing: AnyElement,
    cx: &App,
) -> Div {
    h_flex()
        .gap_3()
        .child(Icon::new(icon).size(px(18.)).text_color(cx.theme().primary))
        .child(
            div()
                .flex_1()
                .text_base()
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .child(trailing)
}
