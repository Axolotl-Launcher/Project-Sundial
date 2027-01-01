// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::ButtonVariants;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, FontWeight, Icon, Pixels, ScrollHandle,
    SurfaceLevels, Window, div, h_flex, library, linear_color_stop, linear_gradient, px, v_flex,
};

use crate::i18n::tr;

use super::RootView;
use super::recent::{elapsed, now, version_text};

const CARD_RADIUS: Pixels = px(18.);
const TILE_GAP: Pixels = px(12.);
const PINNED_ACTION: Pixels = axlauncher_ui::BUTTON_HEIGHT;

impl super::WidgetLayout {
    fn switch_pinned_view(&mut self, list: bool) {
        if self.pinned_list != list {
            self.pinned_list = list;
            self.pinned_scroll = ScrollHandle::new();
        }
    }
}

impl RootView {
    fn pinned_heading(&self, cx: &Context<'_, Self>) -> Div {
        let list = self.home.widgets.pinned_list;
        let manage = library::button("home-pinned-manage", library::Tone::Normal, cx)
            .rounded_full()
            .h(px(30.))
            .px_2()
            .icon(DesignIcon::Settings)
            .label(tr(cx, "home.pinned.manage"))
            .on_click(cx.listener(|view, _, window, cx| {
                view.show_instances(window, cx);
            }));
        let switch = axlauncher_ui::QuietTabs::capsule("home-pinned-view")
            .tab(
                Some(Icon::new(DesignIcon::List)),
                tr(cx, "discover.layout.list"),
            )
            .tab(
                Some(Icon::new(DesignIcon::LayoutGrid)),
                tr(cx, "discover.layout.grid"),
            )
            .selected_index(usize::from(!list))
            .on_change(cx.listener(|view, index: &usize, _, cx| {
                view.home.widgets.switch_pinned_view(*index == 0);
                cx.notify();
            }));
        let tools = h_flex().gap_2().child(switch).child(manage);
        card_heading(
            DesignIcon::Pin,
            tr(cx, "home.pinned.title"),
            tools.into_any_element(),
            cx,
        )
    }

    pub(super) fn pinned_instances(
        &self,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let pinned: Vec<_> = self
            .instances
            .entries()
            .filter(|entry| self.favorite(entry))
            .collect();
        let list = self.home.widgets.pinned_list;
        let result = card(cx).child(self.pinned_heading(cx));
        if pinned.is_empty() {
            return result.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(DesignIcon::Pin).size(px(26.)))
                    .child(tr(cx, "home.pinned.empty")),
            );
        }
        let available = width - px(32.);
        let columns = ((available + TILE_GAP) / (px(158.) + TILE_GAP))
            .floor()
            .max(1.);
        let tile_width = (available + TILE_GAP) / columns - TILE_GAP;
        let overflow = pinned.len() > columns as usize;
        let time = now();
        let tiles = pinned
            .into_iter()
            .map(|instance| self.pinned_tile(instance, time, tile_width, window, cx));
        let scroll = self.home.widgets.pinned_scroll.clone();
        let body = if list {
            let rows = v_flex().gap_2().children(tiles);
            super::scroll_list("pinned-list", rows, scroll, cx)
        } else {
            let row = h_flex()
                .gap(TILE_GAP)
                .when(!overflow, |v| v.justify_center())
                .children(tiles);
            cover_strip(row, scroll, overflow, cx)
        };
        result.child(body)
    }

    fn pinned_tile(
        &self,
        instance: &Instance,
        time: u64,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Stateful<Div> {
        let directory = instance.location().directory().to_owned();
        let current = self.instances.is_selected(&directory);
        let list = self.home.widgets.pinned_list;
        let caption = tile_caption(instance, time, list, cx);
        let id =
            axlauncher_ui::ElementId::Name(format!("home-pinned:{}", directory.display()).into());
        let play = self
            .library_play_with_tone(instance, false, library::Tone::Primary, cx)
            .min_w(PINNED_ACTION)
            .size(PINNED_ACTION)
            .px_0()
            .content_gap(px(0.))
            .label("");
        let art = self
            .resolved_cover(instance, id.clone(), window, cx)
            .map(pinned_art);
        let dark = cx.theme().is_dark();
        div()
            .id(id)
            .relative()
            .when(list, |v| v.w_full().h(px(68.)))
            .when(!list, |v| v.w(width).h_full())
            .flex_shrink_0()
            .rounded(axlauncher_ui::PINNED_COVER_RADIUS)
            .cursor_pointer()
            .on_click(
                cx.listener(move |view, _, _, cx| view.select_instance(directory.clone(), cx)),
            )
            .bg(SurfaceLevels::current(cx).raised)
            .map(|tile| self.track_cover(tile, instance))
            .text_color(if dark {
                library::banner_text()
            } else {
                cx.theme().foreground
            })
            .children(art)
            .child(pinned_shade(list, dark, cx))
            .when(current && !list, |tile| {
                tile.child(current_badge(cx).absolute().top_2().left_2())
            })
            .child(
                h_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .p_3()
                    .gap_2()
                    .when(!list, |v| v.items_end())
                    .when(list, |v| {
                        v.top_0()
                            .items_center()
                            .child(self.instance_icon(instance, false, cx).size(px(40.)))
                    })
                    .child(caption)
                    .when(current && list, |row| row.child(current_badge(cx)))
                    .child(play),
            )
    }
}

fn pinned_shade(list: bool, dark: bool, cx: &App) -> Div {
    let layer = div()
        .absolute()
        .inset_0()
        .rounded(axlauncher_ui::PINNED_COVER_RADIUS);
    if dark {
        return if list {
            layer.bg(axlauncher_ui::rgba(0x090D20BF))
        } else {
            library::banner_shade().rounded(axlauncher_ui::PINNED_COVER_RADIUS)
        };
    }
    let white = SurfaceLevels::current(cx).card;
    let (start, end) = if list { (0.16, 1.) } else { (0.48, 0.84) };
    layer.bg(linear_gradient(
        180.,
        linear_color_stop(white.opacity(if list { 0.64 } else { 0. }), start),
        linear_color_stop(white.opacity(0.90), end),
    ))
}

fn pinned_art(image: axlauncher_ui::Img) -> axlauncher_ui::Img {
    image
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .min_w_full()
        .max_w_full()
        .min_h_full()
        .max_h_full()
        .rounded(axlauncher_ui::PINNED_COVER_RADIUS)
}

fn cover_strip(row: Div, scroll: ScrollHandle, overflow: bool, cx: &App) -> Div {
    let viewport = axlauncher_ui::page_scroll("pinned-covers", row)
        .horizontal()
        .track_scroll(&scroll)
        .without_scrollbar();
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .when(overflow, |v| {
            v.pb(px(16.)).child(super::scrollbar(&scroll, true, cx))
        })
        .child(viewport)
}

fn tile_caption(instance: &Instance, time: u64, list: bool, cx: &App) -> Div {
    let version = version_text(instance, cx);
    let ago = elapsed(instance.play_history().1, time, cx);
    v_flex()
        .min_w_0()
        .flex_1()
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .truncate()
                .child(instance.name().to_owned()),
        )
        .child(div().text_xs().truncate().child(if list {
            format!("{version} · {ago}")
        } else {
            version
        }))
        .when(!list, |v| v.child(div().text_xs().truncate().child(ago)))
}

fn current_badge(cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded(px(7.))
        .bg(SurfaceLevels::current(cx).card.opacity(0.86))
        .text_color(cx.theme().foreground)
        .text_xs()
        .child(tr(cx, "home.pinned.current"))
}

pub(super) fn card(cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    v_flex()
        .p_4()
        .gap_3()
        .rounded(CARD_RADIUS)
        .bg(surfaces.card)
        .shadow(axlauncher_ui::panel_shadow(cx))
}

const FOOTER_HEIGHT: Pixels = px(66.);

pub(super) fn footer(cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    v_flex()
        .mx(px(-16.))
        .mb(px(-16.))
        .px_4()
        .h(FOOTER_HEIGHT)
        .flex_shrink_0()
        .justify_center()
        .rounded_b(CARD_RADIUS)
        .bg(if cx.theme().is_dark() {
            surfaces.raised.opacity(0.72)
        } else {
            surfaces.floor
        })
}

pub(super) fn action_footer(action: axlauncher_ui::Button, cx: &App) -> Div {
    let accent = cx.theme().sidebar_accent_foreground;
    let style = axlauncher_ui::kit::component::button::ButtonCustomVariant::new(cx)
        .color(cx.theme().primary.opacity(0.65))
        .foreground(accent)
        .hover(cx.theme().primary.opacity(0.23))
        .active(cx.theme().primary.opacity(0.32));
    footer(cx).items_end().child(
        action
            .custom(style)
            .h(px(34.))
            .px_4()
            .rounded_full()
            .text_color(accent)
            .icon_color(accent),
    )
}

pub(super) fn card_heading(
    icon: DesignIcon,
    title: &'static str,
    trailing: AnyElement,
    cx: &App,
) -> Div {
    h_flex()
        .gap_3()
        .min_h(px(36.))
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
