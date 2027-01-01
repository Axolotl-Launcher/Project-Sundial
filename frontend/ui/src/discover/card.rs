// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use gpui_kit::{
    base::{LogicalStyledExt, Transition, transition},
    component::Colorize,
};

use crate::{
    ActiveTheme, App, Button, Div, ElementId, FontWeight, Img, InteractiveElement, Palette,
    ParentElement, Pixels, SharedString, Skeleton, Stateful, StatefulInteractiveElement, Styled,
    Window, div, h_flex, px, relative, rgb, tokens, v_flex,
};

#[cfg(all(test, feature = "test-support"))]
use crate::IntoElement;
use crate::discover_cover::{
    COVER_BOTTOM_RADIUS, COVER_RADIUS, project_cover, project_cover_height, result_icon,
};
#[cfg(test)]
use crate::discover_cover::{COVER_HEIGHT, FALLBACK_ICON, name_color};

const CARD_RADIUS: Pixels = px(20.);
const CARD_INSET: Pixels = px(6.);
const BADGE_SIZE: Pixels = px(50.);
const BADGE_RADIUS: Pixels = px(14.);
const BADGE_RING: Pixels = px(4.);
const BADGE_OVERLAP: Pixels = px(26.);
const PILL_HEIGHT: Pixels = tokens::CONTROL_HEIGHT;
const PILL_RADIUS: Pixels = tokens::CONTROL_RADIUS;
const PILL_WIDTH: Pixels = px(76.);
pub(super) const PILL_INSET: Pixels = px(10.);
const CARD_BODY_TOP: Pixels = px(4.);
const CARD_BODY_X: Pixels = px(10.);
const CARD_TITLE: Pixels = px(16.);
const CARD_TITLE_LINE: Pixels = px(24.);
pub(super) const CARD_META: Pixels = px(12.5);
const CARD_META_LINE: Pixels = px(18.);
const CARD_SUMMARY: Pixels = px(13.);
const CARD_SUMMARY_LINE: Pixels = px(20.);
pub(super) const META_ICON: Pixels = px(14.);
pub(super) const MARKER_HEIGHT: Pixels = tokens::TAG_HEIGHT;
const HOVER_LIFT: Pixels = px(2.);

fn card_padding() -> Pixels {
    CARD_INSET - px(1.)
}

pub fn project_card_height(compact: bool) -> Pixels {
    project_cover_height(compact) + px(96.)
}

pub struct ProjectCard {
    pub frame: Stateful<Div>,
    pub surface: Div,
    pub action: Option<Div>,
}

pub fn project_card(
    id: impl Into<ElementId>,
    selected: bool,
    previewed: bool,
    window: &mut Window,
    cx: &mut App,
) -> ProjectCard {
    let id = id.into();
    let focus = window
        .use_keyed_state((id.clone(), "focus"), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone();
    let hovered = window.use_keyed_state((id.clone(), "hover"), cx, |_, _| false);
    let motion = cx.theme().motion_tokens();
    let timing = Transition::new(motion.duration_fast).easing(motion.easing_move.clone());
    let lift = f32::from(*hovered.read(cx));
    let progress = transition((id.clone(), "lift"), lift, timing, window, cx);
    let frame = div()
        .id(id)
        .track_focus(&focus)
        .relative()
        .min_w_0()
        .cursor_pointer()
        .on_hover(move |over, _, cx| {
            hovered.update(cx, |value, cx| {
                *value = *over;
                cx.notify();
            });
        });
    let colors = Palette::current(cx).colors();
    let fill: crate::Hsla = rgb(if selected {
        colors.project_selected
    } else {
        colors.card
    })
    .into();
    let hover = if progress > 0. {
        cx.theme().foreground.mix_oklab(fill, 0.045 * progress)
    } else {
        fill
    };
    let border = cx.theme().ring.opacity(if previewed { 0.68 } else { 0. });
    let focused = focus.contains_focused(window, cx);
    let opacity = if focused { 1. } else { progress };
    let shadow = if focused && window.last_input_was_keyboard() {
        crate::surfaces::focus_shadows(cx)
    } else {
        crate::panel_shadow(cx)
    };
    let surface = card_surface()
        .size_full()
        .top(-HOVER_LIFT * progress)
        .bg(hover)
        .shadow(shadow)
        .border_color(border);
    ProjectCard {
        frame,
        surface,
        action: (opacity > 0.).then(|| card_action_slot().opacity(opacity)),
    }
}

fn card_surface() -> Div {
    v_flex()
        .relative()
        .min_w_0()
        .border_1()
        .p(card_padding())
        .rounded(CARD_RADIUS)
}

pub fn project_badge(name: &str, icon: Option<Img>, compact: bool, cx: &App) -> Div {
    badge_surface(compact, cx).child(result_icon(name, icon, BADGE_SIZE, BADGE_RADIUS, cx))
}

fn badge_surface(compact: bool, cx: &App) -> Div {
    h_flex()
        .absolute()
        .left(card_padding() + CARD_BODY_X - BADGE_RING)
        .top(card_padding() + project_cover_height(compact) - BADGE_OVERLAP - BADGE_RING)
        .size(BADGE_SIZE + BADGE_RING * 2.)
        .p(BADGE_RING)
        .items_center()
        .justify_center()
        .rounded(BADGE_RADIUS + BADGE_RING)
        .bg(rgb(Palette::current(cx).colors().card))
}

pub fn project_card_skeleton(slot: usize, compact: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let fill = theme.secondary_hover;
    let cover = project_cover(None, cx)
        .h(project_cover_height(compact))
        .id("cover")
        .child(
            Skeleton::new()
                .size_full()
                .rounded_t(COVER_RADIUS)
                .rounded_b(COVER_BOTTOM_RADIUS)
                .bg(theme.secondary),
        );
    let badge = badge_surface(compact, cx)
        .id("badge")
        .child(Skeleton::new().size_full().rounded(BADGE_RADIUS).bg(fill));
    let line = || Skeleton::new().h_3().rounded_md().bg(fill);
    let title_width = match slot % 3 {
        0 => 0.62,
        1 => 0.46,
        _ => 0.76,
    };
    let text = card_text()
        .child(
            h_flex()
                .id("title")
                .pl(BADGE_SIZE + px(12.))
                .h(CARD_TITLE_LINE)
                .child(line().h_4().w(relative(title_width))),
        )
        .child(
            h_flex()
                .id("summary")
                .h(CARD_SUMMARY_LINE)
                .child(line().w(relative(if slot.is_multiple_of(2) { 0.91 } else { 0.78 }))),
        )
        .child(
            card_facts()
                .child(div().id("downloads").w(relative(0.17)).child(line()))
                .child(div().id("follows").w(relative(0.14)).child(line()))
                .child(div().id("updated").w(relative(0.22)).child(line())),
        );
    card_surface()
        .id(("catalog-loading-card", slot))
        .h(project_card_height(compact))
        .border_color(theme.transparent)
        .bg(rgb(Palette::current(cx).colors().card))
        .child(cover)
        .child(badge)
        .child(text)
}

fn card_action_slot() -> Div {
    h_flex()
        .absolute()
        .left(CARD_BODY_X + BADGE_SIZE + PILL_INSET)
        .right(PILL_INSET)
        .bottom(PILL_INSET)
        .justify_end()
}

pub fn card_action(id: impl Into<ElementId>, emphasized: bool, cx: &App) -> Button {
    let button = if emphasized {
        crate::primary_button(id, false, cx)
    } else {
        crate::secondary_button(id, false, cx)
    };
    card_action_shape(button)
        .ps(tokens::BUTTON_END, cx)
        .pe(px(14.), cx)
        .font_weight(FontWeight::BOLD)
}

pub fn card_action_shape(button: Button) -> Button {
    button
        .h(PILL_HEIGHT)
        .min_w(PILL_WIDTH)
        .max_w_full()
        .text_size(px(13.5))
        .icon_size(px(16.))
        .rounded(PILL_RADIUS)
}

pub fn card_text() -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        .pt(CARD_BODY_TOP)
        .px(CARD_BODY_X)
}

pub fn card_title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .pl(BADGE_SIZE + px(12.))
        .h(CARD_TITLE_LINE)
        .truncate()
        .text_size(CARD_TITLE)
        .line_height(CARD_TITLE_LINE)
        .font_weight(FontWeight::BOLD)
        .text_color(crate::DiscoverColors::current(cx).title)
        .child(text.into())
}

pub fn card_facts() -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .h(CARD_META_LINE)
        .overflow_hidden()
        .gap_3()
        .text_size(CARD_META)
        .line_height(CARD_META_LINE)
        .font_weight(tokens::INPUT_WEIGHT)
}

pub fn card_summary(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .h(CARD_SUMMARY_LINE)
        .truncate()
        .text_size(CARD_SUMMARY)
        .line_height(CARD_SUMMARY_LINE)
        .text_color(crate::DiscoverColors::current(cx).body)
        .child(text.into())
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/discover/card.rs"]
mod tests;
