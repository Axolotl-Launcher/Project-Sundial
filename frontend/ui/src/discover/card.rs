// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Discover's grid card from the Figma page "发现 / 模组预览与安装": the cover,
//! the icon overlapping its edge, the action pill and the text below. The
//! caller fills the slots and owns every interaction.

use gpui_kit::{base::LogicalStyledExt, component::Colorize};

use crate::{
    ActiveTheme, AnyElement, App, Button, Div, ElementId, FontWeight, Icon, IconName, Img,
    InteractiveElement, IntoElement, ObjectFit, Palette, ParentElement, Pixels, SharedString,
    Skeleton, Stateful, Styled, StyledImage, div, h_flex, px, relative, rgb, rgba, tokens, v_flex,
};

const CARD_RADIUS: crate::Pixels = px(19.);
const CARD_INSET: crate::Pixels = px(6.);
const COVER_HEIGHT: crate::Pixels = px(158.);
pub(crate) const COVER_RADIUS: crate::Pixels = px(14.);
const BADGE_SIZE: crate::Pixels = px(60.);
const BADGE_RADIUS: crate::Pixels = px(16.);
const BADGE_RING: crate::Pixels = px(3.);
const BADGE_START: crate::Pixels = px(10.);
const BADGE_OVERLAP: crate::Pixels = px(40.);
const PILL_HEIGHT: crate::Pixels = px(36.);
const PILL_RADIUS: crate::Pixels = px(18.);
const PILL_WIDTH: crate::Pixels = px(94.);
const PILL_END: crate::Pixels = px(10.);
const PILL_TRAILING: crate::Pixels = px(16.);
const PILL_BOTTOM: crate::Pixels = px(4.);
const CARD_BODY_TOP: crate::Pixels = px(28.);
const CARD_BODY_X: crate::Pixels = px(12.);
const CARD_BODY_BOTTOM: crate::Pixels = px(14.);
const CARD_TITLE: crate::Pixels = px(17.);
const CARD_TITLE_LINE: crate::Pixels = px(25.);
const CARD_META: crate::Pixels = px(13.);
const CARD_META_LINE: crate::Pixels = px(20.);
const CARD_SUMMARY: crate::Pixels = px(14.);
const CARD_SUMMARY_LINE: crate::Pixels = px(22.);
const META_ICON: crate::Pixels = px(15.);
const META_DOT: crate::Pixels = px(3.);
const FALLBACK_ICON: crate::Pixels = px(72.);
const FALLBACK_RADIUS: crate::Pixels = px(18.);
const PICKED_HEIGHT: crate::Pixels = px(26.);
const PICKED_RADIUS: crate::Pixels = px(9.);
const PICKED_INSET: crate::Pixels = px(10.);

/// Builds a grid card. Selected and previewed cards take distinct surfaces so
/// a pending choice never reads like the open preview.
pub fn project_card(
    id: impl Into<ElementId>,
    selected: bool,
    previewed: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = Palette::current(cx).colors();
    let fill: crate::Hsla = rgb(if selected {
        colors.project_selected
    } else {
        colors.card
    })
    .into();
    let hover = cx.theme().foreground.mix_oklab(fill, 0.045);
    let border = if previewed {
        cx.theme().ring.opacity(0.68)
    } else {
        cx.theme().border
    };
    card_surface()
        .id(id)
        .bg(fill)
        .border_color(border)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
}

fn card_surface() -> Div {
    v_flex()
        .relative()
        .min_w_0()
        .border_1()
        .p(CARD_INSET - px(1.))
        .rounded(CARD_RADIUS)
}

/// Builds a card's cover well, with room for [`cover_fallback`] while the image is absent.
pub fn project_cover(image: Option<Img>, cx: &App) -> Div {
    div()
        .relative()
        .w_full()
        .h(COVER_HEIGHT)
        .flex_shrink_0()
        .overflow_hidden()
        .rounded_t(COVER_RADIUS)
        .bg(rgb(Palette::current(cx).colors().project_cover))
        .children(image.map(|image| {
            image
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded_t(COVER_RADIUS)
        }))
}

/// Builds the icon-based cover for a project without showcase art.
///
/// When `backdrop` is ready, the same icon's blurred, dimmed colors fill the
/// well behind the foreground icon. Callers own its placement because the
/// cached raster carries a gutter outside the visible area. A real icon is only
/// clipped to the rounded square: the well has no backing fill, so transparent
/// regions reveal the backdrop instead of a gray or white pad. Without an icon
/// the previous solid placeholder is kept untouched.
pub fn cover_fallback(icon: Option<Img>, backdrop: Option<AnyElement>, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    let has_icon = icon.is_some();
    let blurred = has_icon.then_some(backdrop).flatten();
    let icon_well = h_flex()
        .relative()
        .size(FALLBACK_ICON)
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(FALLBACK_RADIUS);
    let icon_well = if has_icon {
        icon_well
    } else {
        icon_well.bg(rgb(colors.card))
    };
    h_flex()
        .relative()
        .size_full()
        .items_center()
        .justify_center()
        .bg(rgb(colors.project_cover))
        .children(blurred)
        .child(icon_well.child(project_icon_image(icon, FALLBACK_RADIUS, cx)))
}

/// Builds the project icon that overlaps the cover's lower edge; its ring takes
/// the card fill so the icon appears cut into the cover.
pub fn project_badge(selected: bool, icon: Option<Img>, cx: &App) -> Div {
    badge_surface(selected, cx).child(project_icon_image(icon, BADGE_RADIUS - BADGE_RING, cx))
}

fn badge_surface(selected: bool, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    let ring = if selected {
        colors.project_selected
    } else {
        colors.card
    };
    h_flex()
        .absolute()
        .left(BADGE_START)
        .top(CARD_INSET + COVER_HEIGHT - BADGE_OVERLAP)
        .size(BADGE_SIZE)
        .p(BADGE_RING)
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(BADGE_RADIUS)
        .bg(rgb(ring))
}

/// The cover, badge, action and text occupy their final slots throughout loading.
pub fn project_card_skeleton(slot: usize, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let fill = theme.secondary_hover;
    let cover = project_cover(None, cx).id("cover").child(
        Skeleton::new()
            .size_full()
            .rounded_t(COVER_RADIUS)
            .bg(theme.secondary),
    );
    let badge = badge_surface(false, cx).id("badge").child(
        Skeleton::new()
            .size_full()
            .rounded(BADGE_RADIUS - BADGE_RING)
            .bg(fill),
    );
    let action = card_action_slot().id("action").child(
        Skeleton::new()
            .w(PILL_WIDTH)
            .h(PILL_HEIGHT)
            .rounded(PILL_RADIUS)
            .bg(fill),
    );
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
                .h(CARD_TITLE_LINE)
                .child(line().h_4().w(relative(title_width))),
        )
        .child(
            card_facts()
                .h(CARD_META_LINE)
                .child(div().id("author").w(relative(0.28)).child(line()))
                .child(div().id("downloads").w(relative(0.17)).child(line()))
                .child(div().id("follows").w(relative(0.14)).child(line())),
        )
        .child(
            h_flex()
                .id("summary")
                .mt_1()
                .h(CARD_SUMMARY_LINE)
                .child(line().w(relative(if slot.is_multiple_of(2) { 0.91 } else { 0.78 }))),
        );
    card_surface()
        .id(("catalog-loading-card", slot))
        .border_color(theme.border)
        .bg(rgb(Palette::current(cx).colors().card))
        .child(cover)
        .child(badge)
        .child(action)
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
pub fn card_action_slot() -> Div {
    h_flex()
        .absolute()
        .left(BADGE_START + BADGE_SIZE + PILL_END)
        .right(PILL_END)
        .top(CARD_INSET + COVER_HEIGHT - PILL_HEIGHT / 2. - PILL_BOTTOM)
        .justify_end()
}

/// Builds the always-visible card action; emphasized for download and install.
pub fn card_action(id: impl Into<ElementId>, emphasized: bool, cx: &App) -> Button {
    let button = if emphasized {
        crate::primary_button(id, false, cx)
    } else {
        crate::secondary_button(id, false, cx)
    };
    card_action_shape(button)
        .ps(tokens::BUTTON_END, cx)
        .pe(PILL_TRAILING, cx)
        .font_weight(FontWeight::BOLD)
}

/// Gives an action built elsewhere the card action's pill shape.
pub fn card_action_shape(button: Button) -> Button {
    button
        .h(PILL_HEIGHT)
        .min_w(PILL_WIDTH)
        .max_w_full()
        .rounded(PILL_RADIUS)
}

/// Shows installed content in the result's action slot without offering an action.
pub fn installed_content_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let colors = Palette::current(cx).colors();
    let tone = rgb(colors.teal);
    crate::secondary_button(id, true, cx)
        .bg(rgba(colors.teal_fill))
        .text_color(tone)
        .icon_color(tone)
        .icon(IconName::Check)
        .label(label)
}

/// Builds the marker that a card is in the pending selection.
pub fn picked_marker(label: impl Into<SharedString>, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .absolute()
        .left(PICKED_INSET)
        .top(PICKED_INSET)
        .h(PICKED_HEIGHT)
        .px_2()
        .gap_1()
        .rounded(PICKED_RADIUS)
        .bg(rgb(colors.accent_soft))
        .text_size(tokens::SELECT_TEXT)
        .font_weight(tokens::SELECT_WEIGHT)
        .text_color(rgb(colors.accent_text))
        .child(
            Icon::new(IconName::Check)
                .size(tokens::MENU_CHECK_SIZE)
                .text_color(rgb(colors.accent_text)),
        )
        .child(label.into())
}

/// Builds the card body under the cover for the title, facts and summary.
pub fn card_text() -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .gap_0p5()
        .pt(CARD_BODY_TOP)
        .px(CARD_BODY_X)
        .pb(CARD_BODY_BOTTOM)
}

/// Builds a card's project name.
pub fn card_title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .truncate()
        .text_size(CARD_TITLE)
        .line_height(CARD_TITLE_LINE)
        .font_weight(FontWeight::BOLD)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

/// Builds the author, downloads and popularity line.
pub fn card_facts() -> Div {
    h_flex()
        .w_full()
        .min_w_0()
        .gap_2()
        .text_size(CARD_META)
        .line_height(CARD_META_LINE)
        .font_weight(tokens::INPUT_WEIGHT)
}

/// Builds the author at the start of the facts line.
pub fn card_author(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Builds the dot between the author and the statistics.
pub fn card_separator(cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .size(META_DOT)
        .rounded_full()
        .bg(cx.theme().muted_foreground.opacity(0.7))
}

/// Builds a statistic with its icon, such as downloads or followers.
pub fn card_stat(icon: impl Into<Icon>, value: impl Into<SharedString>, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .flex_shrink_0()
        .gap_1()
        .text_color(rgb(colors.icon_button_foreground))
        .child(icon.into().size(META_ICON))
        .child(value.into())
}

/// Builds the one-line project summary that ends a card.
pub fn card_summary(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .mt_1()
        .truncate()
        .text_size(CARD_SUMMARY)
        .line_height(CARD_SUMMARY_LINE)
        .text_color(rgb(Palette::current(cx).colors().icon_button_foreground))
        .child(text.into())
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/discover/card.rs"]
mod tests;
