// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The title bar's trailing tools: the download center trigger and the account capsule.

use gpui_kit::component::{Sizable as _, spinner::Spinner};
use gpui_kit::prelude::FluentBuilder;

use crate::gpui::{ContentMask, canvas, fill};
use crate::{
    ActiveTheme, App, DesignIcon, Div, Icon, InteractiveElement as _, IntoElement, Palette,
    ParentElement, Pixels, SharedString, Styled, div, h_flex, px, rgb, tokens,
};

pub(super) const TOOL_HEIGHT: Pixels = px(34.);
const PILL_RADIUS: Pixels = px(12.);
const PILL_START: Pixels = px(10.);
const PILL_END: Pixels = px(8.);
const PILL_GAP: Pixels = px(8.);
const PILL_NAME_MAX: Pixels = px(190.);
const PILL_ICON: Pixels = px(18.);
const PILL_NAME_TEXT: Pixels = px(13.);
const PILL_SPEED_TEXT: Pixels = px(12.);
const PILL_LINE: Pixels = px(20.);
const COUNT_SIZE: Pixels = px(20.);
const COUNT_TEXT: Pixels = px(12.);
const COUNT_LIMIT: usize = 99;
const CAPSULE_RADIUS: Pixels = px(16.);
const CAPSULE_START: Pixels = px(5.);
const CAPSULE_END: Pixels = px(10.);
const CAPSULE_AVATAR: Pixels = px(24.);
const CAPSULE_AVATAR_RADIUS: Pixels = px(6.);
const CAPSULE_NAME_MAX: Pixels = px(140.);
const CAPSULE_CHEVRON: Pixels = px(14.);

/// The bare download glyph shown while nothing is transferring.
pub fn title_download_idle(open: bool, cx: &App) -> Div {
    let highlight = cx.theme().primary;
    h_flex()
        .size(TOOL_HEIGHT)
        .flex_shrink_0()
        .justify_center()
        .text_color(if open {
            highlight
        } else {
            cx.theme().foreground
        })
        .hover(move |style| style.text_color(highlight))
        .child(Icon::new(DesignIcon::ArrowDownToLine).size(PILL_ICON))
}

/// The download trigger while tasks run: its background fills with `progress` percent.
///
/// An unmeasured task passes no progress and shows the base surface alone.
pub fn title_download_active(
    name: impl Into<SharedString>,
    speed: Option<SharedString>,
    count: usize,
    progress: Option<f32>,
    cx: &App,
) -> Div {
    let colors = Palette::current(cx).colors();
    let indicator = progress.map(|percent| {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                // Clip a full-size rounded fill so only the moving edge is straight.
                let mut mask = ContentMask { bounds };
                mask.bounds.size.width *= (percent / 100.).clamp(0., 1.);
                let highlight = fill(bounds, rgb(colors.progress_fill)).corner_radii(PILL_RADIUS);
                window.with_content_mask(Some(mask), |window| window.paint_quad(highlight));
            },
        )
        .absolute()
        .inset_0()
    });
    let content = h_flex()
        .relative()
        .h_full()
        .pl(PILL_START)
        .pr(PILL_END)
        .gap(PILL_GAP)
        .child(
            Spinner::new()
                .with_size(PILL_ICON)
                .color(cx.theme().foreground),
        )
        .child(
            div()
                .max_w(PILL_NAME_MAX)
                .truncate()
                .text_size(PILL_NAME_TEXT)
                .line_height(PILL_LINE)
                .font_weight(tokens::SELECT_WEIGHT)
                .text_color(cx.theme().foreground)
                .child(name.into()),
        )
        .children(speed.map(|speed| {
            div()
                .flex_shrink_0()
                .text_size(PILL_SPEED_TEXT)
                .line_height(PILL_LINE)
                .font_weight(tokens::INPUT_WEIGHT)
                .text_color(rgb(colors.icon_button_foreground))
                .child(speed)
        }))
        .child(title_count_badge(count, cx));
    div()
        .relative()
        .h(TOOL_HEIGHT)
        .flex_shrink_0()
        .rounded(PILL_RADIUS)
        .overflow_hidden()
        .bg(rgb(colors.toolbar))
        .children(indicator)
        .child(content)
}

/// The number of running tasks on the success color, capped at 99.
pub fn title_count_badge(count: usize, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .h(COUNT_SIZE)
        .min_w(COUNT_SIZE)
        .px_1()
        .flex_shrink_0()
        .justify_center()
        .rounded_full()
        .bg(rgb(colors.teal))
        .text_size(COUNT_TEXT)
        .font_weight(crate::FontWeight::BOLD)
        .text_color(rgb(colors.on_teal))
        .child(count.min(COUNT_LIMIT).to_string())
}

/// The account capsule: avatar, name and a chevron. `current` outlines it in the accent.
pub fn title_account_capsule(
    avatar: impl IntoElement,
    name: impl Into<SharedString>,
    current: bool,
    cx: &App,
) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .h(TOOL_HEIGHT)
        .flex_shrink_0()
        .pl(CAPSULE_START)
        .pr(CAPSULE_END)
        .gap(PILL_GAP)
        .rounded(CAPSULE_RADIUS)
        .bg(cx.theme().title_bar)
        .hover(|style| style.bg(cx.theme().secondary_hover))
        .border_1()
        .border_color(cx.theme().title_bar_border)
        .when(current, |capsule| capsule.border_color(cx.theme().primary))
        .child(
            h_flex()
                .size(CAPSULE_AVATAR)
                .flex_shrink_0()
                .justify_center()
                .overflow_hidden()
                .rounded(CAPSULE_AVATAR_RADIUS)
                .bg(rgb(colors.menu_picker_well))
                .text_color(cx.theme().muted_foreground)
                .child(avatar),
        )
        .child(
            div()
                .max_w(CAPSULE_NAME_MAX)
                .truncate()
                .text_size(tokens::CONTROL_TEXT)
                .line_height(PILL_LINE)
                .font_weight(tokens::SELECT_WEIGHT)
                .text_color(cx.theme().foreground)
                .child(name.into()),
        )
        .child(
            Icon::new(DesignIcon::ChevronDown)
                .size(CAPSULE_CHEVRON)
                .text_color(rgb(colors.icon_button_foreground)),
        )
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/shell/title_tools.rs"]
mod tests;
