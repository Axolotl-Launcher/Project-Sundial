// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Discover result cards and shared result metadata.

use gpui_kit::{
    base::{LogicalStyledExt, Transition, transition},
    component::Colorize,
};

use crate::{
    ActiveTheme, AnyElement, App, Button, Div, ElementId, FontWeight, Icon, Img,
    InteractiveElement, IntoElement, ObjectFit, Palette, ParentElement, Pixels, SharedString,
    Skeleton, Stateful, StatefulInteractiveElement, Styled, StyledImage, Window, div, h_flex, hsla,
    px, relative, rgb, tokens, v_flex,
};

const CARD_RADIUS: Pixels = px(20.);
const CARD_INSET: Pixels = px(6.);
const COVER_HEIGHT: Pixels = px(160.);
const COMPACT_COVER_HEIGHT: Pixels = px(124.);
const COVER_RADIUS: Pixels = px(15.);
const COVER_BOTTOM_RADIUS: Pixels = px(8.);
const BADGE_SIZE: Pixels = px(50.);
const BADGE_RADIUS: Pixels = px(15.);
const BADGE_RING: Pixels = px(3.);
const BADGE_OVERLAP: Pixels = px(26.);
const PILL_HEIGHT: Pixels = px(34.);
const PILL_RADIUS: Pixels = px(17.);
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
const FALLBACK_ICON: Pixels = px(72.);
const FALLBACK_RADIUS: Pixels = px(20.);
pub(super) const MARKER_HEIGHT: Pixels = px(26.);
const HOVER_LIFT: Pixels = px(2.);

fn card_padding() -> Pixels {
    CARD_INSET - px(1.)
}

pub fn project_cover_height(compact: bool) -> Pixels {
    if compact {
        COMPACT_COVER_HEIGHT
    } else {
        COVER_HEIGHT
    }
}

pub fn project_card_height(compact: bool) -> Pixels {
    project_cover_height(compact) + px(96.)
}

pub struct ProjectCard {
    pub frame: Stateful<Div>,
    pub surface: Div,
    pub action: Option<Div>,
}

/// Builds a grid card. Selected and previewed cards take distinct surfaces so
/// a pending choice never reads like the open preview.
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
    let opacity = if focus.contains_focused(window, cx) {
        1.
    } else {
        progress
    };
    let surface = card_surface()
        .size_full()
        .top(-HOVER_LIFT * progress)
        .bg(hover)
        .shadow(crate::panel_shadow(cx))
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

/// Builds a card's cover well, with room for [`cover_fallback`] while the image is absent.
pub fn project_cover(image: Option<Img>, cx: &App) -> Div {
    cover(image, COVER_HEIGHT, COVER_RADIUS, COVER_BOTTOM_RADIUS, cx)
}

pub fn instance_cover(image: Option<Img>, cx: &App) -> Div {
    cover(image, px(158.), px(14.), Pixels::ZERO, cx)
}

fn cover(image: Option<Img>, height: Pixels, top: Pixels, bottom: Pixels, cx: &App) -> Div {
    div()
        .relative()
        .w_full()
        .h(height)
        .flex_shrink_0()
        .overflow_hidden()
        .rounded_t(top)
        .rounded_b(bottom)
        .bg(rgb(Palette::current(cx).colors().project_cover))
        .children(image.map(|image| {
            image
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded_t(top)
                .rounded_b(bottom)
        }))
}

fn name_color(name: &str) -> crate::Hsla {
    let hue = name
        .bytes()
        .fold(0_u16, |hash, byte| (hash * 31 + u16::from(byte)) % 360);
    hsla(f32::from(hue) / 360., 0.36, 0.45, 1.)
}

pub fn result_icon(name: &str, icon: Option<Img>, size: Pixels, radius: Pixels, cx: &App) -> Div {
    let well = h_flex()
        .size(size)
        .flex_shrink_0()
        .justify_center()
        .rounded(radius);
    if icon.is_some() {
        return well.child(project_icon_image(icon, radius, cx));
    }
    let initial = name
        .trim_start()
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    well.bg(name_color(name))
        .text_color(rgb(Palette::Light.colors().card))
        .text_size(size * 0.46)
        .font_weight(FontWeight::BOLD)
        .child(initial)
}

pub fn cover_fallback(name: &str, icon: Option<Img>, backdrop: Option<Img>, cx: &App) -> Div {
    let fill = if icon.is_some() {
        rgb(Palette::current(cx).colors().project_cover).into()
    } else {
        name_color(name).mix_oklab(cx.theme().background, 0.8)
    };
    h_flex()
        .relative()
        .size_full()
        .items_center()
        .justify_center()
        .rounded_t(COVER_RADIUS)
        .rounded_b(COVER_BOTTOM_RADIUS)
        .bg(fill)
        .children(backdrop.map(|image| {
            image
                .absolute()
                .size_full()
                .object_fit(ObjectFit::Fill)
                .rounded_t(COVER_RADIUS)
                .rounded_b(COVER_BOTTOM_RADIUS)
        }))
        .child(
            result_icon(name, icon, FALLBACK_ICON, FALLBACK_RADIUS, cx)
                .shadow(crate::panel_shadow(cx)),
        )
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

/// The cover, badge, action and text occupy their final slots throughout loading.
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

/// Fits a project icon to its well, with a package glyph while the image is absent.
pub fn project_icon_image(image: Option<Img>, radius: Pixels, cx: &App) -> AnyElement {
    match image {
        Some(image) => image
            .size_full()
            .object_fit(ObjectFit::Contain)
            .rounded(radius)
            .into_any_element(),
        None => Icon::new(crate::DesignIcon::Package)
            .size_4()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
    }
}

/// Places a card's action pill on the cover's lower end corner.
fn card_action_slot() -> Div {
    h_flex()
        .absolute()
        .left(CARD_BODY_X + BADGE_SIZE + PILL_INSET)
        .right(PILL_INSET)
        .bottom(PILL_INSET)
        .justify_end()
}

/// Builds the action shared between the card and row layouts.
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

/// Gives an action built elsewhere the card action's pill shape.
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

/// Builds a card's project name.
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

/// Builds the one-line project summary that ends a card.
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
