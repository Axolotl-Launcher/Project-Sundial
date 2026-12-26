// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{ActiveTheme, Div, div, prelude::*, px};

pub(super) fn scrollbar(
    handle: &axlauncher_ui::ScrollHandle,
    horizontal: bool,
    cx: &axlauncher_ui::App,
) -> Div {
    use axlauncher_ui::kit::base::{Scrollbar, ScrollbarMode};
    let color = cx.theme().sidebar_foreground;
    let bar = if horizontal {
        Scrollbar::horizontal(handle)
    } else {
        Scrollbar::vertical(handle)
    };
    div().absolute().inset_0().child(
        bar.mode(ScrollbarMode::Scrolling)
            .viewport_from_layout()
            .styles(|s| {
                s.track(|t| {
                    t.bg(cx.theme().transparent)
                        .border_color(cx.theme().transparent)
                })
                .thumb(|t| t.bg(color.opacity(0.32)).width(px(4.)).radius(px(4.)))
                .thumb_hover(|t| t.bg(color.opacity(0.55)).width(px(6.)))
                .thumb_active(|t| t.bg(color.opacity(0.75)))
            }),
    )
}

pub(super) fn scroll_list(
    id: &'static str,
    rows: Div,
    scroll: axlauncher_ui::ScrollHandle,
    cx: &axlauncher_ui::App,
) -> Div {
    div()
        .group(id)
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            axlauncher_ui::page_scroll(id, rows)
                .track_scroll(&scroll)
                .without_scrollbar(),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(px(-15.))
                .w(px(14.))
                .invisible()
                .group_hover(id, |s| s.visible())
                .child(scrollbar(&scroll, false, cx)),
        )
        .on_scroll(move |_, _, cx| {
            if scroll.max_offset().y > px(0.) {
                cx.stop_propagation();
            }
        })
}
