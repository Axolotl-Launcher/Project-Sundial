// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    CONTROL_WIDTH, NavigationFrame, TITLE_BAR_HEIGHT, TITLE_BAR_START, TRAFFIC_LIGHT_INSET,
    TitleNavigation, brand_mark, breadcrumb, caption_buttons, drag_region,
    macos_fullscreen_controls, title_tools, title_tools::TOOL_HEIGHT, window_controls,
};
use crate::prelude::*;
use crate::{
    ActiveTheme, AnyElement, App, Decorations, Div, Entity, Pixels, SharedString, Stateful, Window,
    div, h_flex, tokens, v_flex,
};

struct Bar {
    brand: Div,
    tools: Vec<AnyElement>,
    labels: [&'static str; 2],
    dragging: Entity<bool>,
}

pub fn shell_title_bar(
    brand: impl Into<SharedString>,
    navigation: Option<TitleNavigation>,
    tools: Vec<AnyElement>,
    labels: [&'static str; 2],
    (frame, menu): (NavigationFrame, Option<AnyElement>),
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let shared = menu.is_some() && frame.separate < 1.;
    let brand_width =
        shared.then(|| frame.menu_left - title_inset() - path_width(navigation.is_some()));
    let bar = Bar {
        brand: brand_mark(brand.into(), brand_width, window, cx),
        tools,
        labels,
        dragging: window.use_keyed_state("shell-title-bar-drag", cx, |_, _| false),
    };
    let radii = gpui_kit::component::window_corner_radii(window, cx);
    let mut header = v_flex()
        .relative()
        .rounded_tl(radii.top_left)
        .rounded_tr(radii.top_right)
        .w_full()
        .h(TITLE_BAR_HEIGHT + frame.row_height)
        .flex_shrink_0()
        .when(!cfg!(any(windows, target_os = "macos")), |header| {
            header.bg(cx.theme().title_bar)
        });
    let Some(menu) = menu else {
        return header.child(bar.standard(navigation, window, cx));
    };
    if frame.separate < 1. {
        header = header.child(bar.centered(navigation, frame, window, cx));
    } else {
        header = header.child(bar.standard(navigation, window, cx));
    }
    header.child(
        h_flex()
            .absolute()
            .bottom_0()
            .left(frame.menu_left)
            .w(frame.menu_width)
            .h(TITLE_BAR_HEIGHT * (1. - frame.separate) + frame.row_height)
            .justify_center()
            .opacity(frame.top)
            .child(menu),
    )
}

impl Bar {
    fn base(&self) -> Stateful<Div> {
        h_flex()
            .id("shell-title-bar")
            .debug_selector(|| "shell-title-bar".into())
            .w_full()
            .h(TITLE_BAR_HEIGHT)
            .flex_shrink_0()
    }

    fn standard(
        self,
        navigation: Option<TitleNavigation>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let controls = window_controls(window, cx);
        self.base()
            .pl(if cfg!(target_os = "macos") {
                TRAFFIC_LIGHT_INSET
            } else {
                TITLE_BAR_START
            })
            .when(macos_fullscreen(window), |bar| {
                bar.child(macos_fullscreen_controls(self.labels[0], self.labels[1]))
            })
            .child(
                drag_region("shell-title-bar-brand", &self.dragging, window)
                    .flex_shrink_0()
                    .child(self.brand),
            )
            .children(navigation.map(|nav| breadcrumb::title_path(nav, window, cx)))
            .child(
                drag_region("shell-title-bar-drag", &self.dragging, window)
                    .min_w(tokens::NAV_TITLE_MIN_DRAG)
                    .flex_1(),
            )
            .child(title_tools(self.tools))
            .children(controls)
    }

    fn centered(
        self,
        navigation: Option<TitleNavigation>,
        frame: NavigationFrame,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let base = self.base();
        let left = h_flex()
            .h_full()
            .w(frame.menu_left)
            .flex_shrink_0()
            .pl(title_inset());
        let drag = drag_region("shell-title-bar-drag", &self.dragging, window)
            .min_w(tokens::NAV_TITLE_MIN_DRAG)
            .pl(TITLE_BAR_START)
            .child(self.brand);
        let left = if let Some(nav) = navigation {
            let available = frame.menu_left - title_inset() - path_width(true);
            left.child(
                drag.pr(tokens::NAV_TITLE_GUTTER)
                    .flex_shrink_0()
                    .max_w(available),
            )
            .children(nav.back.map(|back| back.flex_shrink_0()))
            .child(nav.trail.mt(tokens::NAV_TEXT_OFFSET))
            .child(drag_region("shell-title-bar-path-drag", &self.dragging, window).flex_1())
        } else {
            left.child(drag.flex_1())
        };
        let mut right = side().debug_selector(|| "shell-end".into()).justify_end();
        let tools = h_flex()
            .debug_selector(|| "shell-tools".into())
            .flex_shrink_0()
            .gap(tokens::NAV_TITLE_TOOL_GAP * frame.account.presence)
            .children(self.tools);
        right = right
            .child(drag_region("shell-title-bar-end-drag", &self.dragging, window).flex_1())
            .child(tools)
            .child(div().w(tokens::NAV_TITLE_GUTTER).flex_shrink_0());
        let controls = window_controls(window, cx);
        right = right
            .when(macos_fullscreen(window), |bar| {
                bar.child(macos_fullscreen_controls(self.labels[0], self.labels[1]))
            })
            .children(controls);
        base.child(left)
            .child(div().w(frame.menu_width).flex_shrink_0())
            .child(right)
    }
}

fn title_inset() -> Pixels {
    if cfg!(target_os = "macos") {
        TRAFFIC_LIGHT_INSET
    } else {
        Pixels::ZERO
    }
}

fn path_width(detail: bool) -> Pixels {
    (tokens::NAV_TITLE_GUTTER + tokens::CONTROL_HEIGHT + tokens::NAV_ROW_HEIGHT) * f32::from(detail)
}

pub(super) fn menu_start(detail: bool) -> Pixels {
    title_inset() + tokens::NAV_TITLE_MIN_DRAG + path_width(detail)
}

pub(super) fn title_bar_width(window: &Window) -> Pixels {
    let width = window.viewport_size().width;
    let Decorations::Client { tiling } = window.window_decorations() else {
        return width;
    };
    let padding = gpui_kit::component::window_paddings(window);
    let borders = f32::from(!tiling.left) + f32::from(!tiling.right);
    width - padding.left - padding.right - tokens::WINDOW_FRAME_BORDER * borders
}

fn side() -> Div {
    h_flex().flex_1().min_w_0().h_full()
}

fn macos_fullscreen(window: &Window) -> bool {
    cfg!(target_os = "macos") && window.is_fullscreen()
}

pub(super) fn title_tools_width(window: &Window) -> Pixels {
    let controls = if macos_fullscreen(window) {
        CONTROL_WIDTH * 2.
    } else {
        CONTROL_WIDTH * caption_buttons(window).map_or(0, Iterator::count) as f32
    };
    controls + TOOL_HEIGHT + tokens::NAV_TITLE_GUTTER * 2.
}
