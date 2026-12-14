// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Discover's header vocabulary from the Figma page "发现 / 模组预览与安装":
//! the page title and kind tabs, the search field and the install target.
//! The caller fills the slots and owns every interaction.

use gpui_kit::base::LogicalStyledExt;

use crate::{
    ActiveTheme, App, Button, ButtonVariants, Div, ElementId, FontWeight, Icon, IconName,
    IntoElement, Palette, ParentElement, SharedString, Styled, div, h_flex, px, rgb, tokens,
    v_flex,
};

const TITLE_TEXT: crate::Pixels = px(25.);
const CHOICE_HEIGHT: crate::Pixels = px(44.);
const CHOICE_RADIUS: crate::Pixels = px(12.);
const CHOICE_START: crate::Pixels = px(14.);
const FILE_ACTION: crate::Pixels = px(40.);
const TITLE_LINE: crate::Pixels = px(36.);
const KIND_HEIGHT: crate::Pixels = px(36.);
const KIND_RADIUS: crate::Pixels = px(12.);
const KIND_ICON: crate::Pixels = px(18.);
const KIND_TEXT: crate::Pixels = px(15.);
const SEARCH_HEIGHT: crate::Pixels = px(52.);
const SEARCH_RADIUS: crate::Pixels = px(16.);
const SEARCH_INSET: crate::Pixels = px(7.);
const SEARCH_TEXT: crate::Pixels = px(16.);
const SEARCH_ICON: crate::Pixels = px(20.);
const SOURCE_HEIGHT: crate::Pixels = px(38.);
const SOURCE_RADIUS: crate::Pixels = px(11.);
const SHORTCUT_SIZE: crate::Pixels = px(24.);
const SHORTCUT_RADIUS: crate::Pixels = px(6.);
const SHORTCUT_TEXT: crate::Pixels = px(12.);
const TARGET_MAX_WIDTH: crate::Pixels = px(320.);
const TARGET_ART: crate::Pixels = px(36.);
const TARGET_ART_RADIUS: crate::Pixels = px(11.);
const TARGET_TITLE: crate::Pixels = px(15.);
const TARGET_SUBTITLE: crate::Pixels = px(12.);

/// Builds the page title at the start of Discover's header row.
pub fn discover_title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .text_size(TITLE_TEXT)
        .line_height(TITLE_LINE)
        .font_weight(FontWeight::BOLD)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

/// Builds a resource kind tab; the selected tab takes a filled surface.
pub fn kind_tab(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &App,
) -> Button {
    let colors = Palette::current(cx).colors();
    let tone = if selected {
        cx.theme().foreground
    } else {
        rgb(colors.icon_button_foreground).into()
    };
    let button = if selected {
        crate::secondary_button(id, false, cx).bg(cx.theme().button_secondary_hover)
    } else {
        Button::new(id).ghost()
    };
    button
        .h(KIND_HEIGHT)
        .ps(tokens::BUTTON_END, cx)
        .pe(tokens::BUTTON_END, cx)
        .rounded(KIND_RADIUS)
        .text_size(KIND_TEXT)
        .text_color(tone)
        .font_weight(if selected {
            FontWeight::BOLD
        } else {
            tokens::INPUT_WEIGHT
        })
        .icon_size(KIND_ICON)
        .icon_color(if selected {
            rgb(colors.accent_text).into()
        } else {
            tone
        })
        .icon(icon.into())
        .toggled(selected)
        .label(label)
}

/// Builds the recessed band that holds the source menu, query and shortcut hint.
pub fn search_field(focused: bool, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    let theme = cx.theme();
    h_flex()
        .flex_1()
        .min_w_0()
        .h(SEARCH_HEIGHT)
        .gap_2()
        .p(SEARCH_INSET - px(1.))
        .rounded(SEARCH_RADIUS)
        .bg(colors.recessed())
        .border_1()
        .border_color(if focused { theme.ring } else { theme.border })
}

/// Builds the query editor inside [`search_field`], without a field of its own.
pub fn bare_search_input(state: &crate::Entity<crate::InputState>, cx: &App) -> crate::Input {
    crate::Input::new(state)
        .appearance(false)
        .flex_1()
        .min_w_0()
        .text_size(SEARCH_TEXT)
        .prefix(
            Icon::new(IconName::Search)
                .size(SEARCH_ICON)
                .text_color(cx.theme().muted_foreground),
        )
}

/// Builds the source trigger at the start of the search field.
pub fn source_trigger(id: impl Into<ElementId>, cx: &App) -> Button {
    crate::secondary_button(id, false, cx)
        .flex_shrink_0()
        .h(SOURCE_HEIGHT)
        .rounded(SOURCE_RADIUS)
        .ps(tokens::BUTTON_START, cx)
        .pe(tokens::SELECT_END, cx)
        .dropdown_caret(true)
}

/// Builds the keyboard hint at the end of the search field.
pub fn shortcut_hint(key: impl Into<SharedString>, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    h_flex()
        .flex_shrink_0()
        .min_w(SHORTCUT_SIZE)
        .h(SHORTCUT_SIZE)
        .px_1p5()
        .justify_center()
        .rounded(SHORTCUT_RADIUS)
        .bg(rgb(colors.tag))
        .text_size(SHORTCUT_TEXT)
        .font_weight(tokens::SELECT_WEIGHT)
        .text_color(rgb(colors.icon_button_foreground))
        .child(key.into())
}

/// Builds the install target trigger at the end of the search row. The
/// target grows with its name up to the reference width, then truncates.
pub fn target_selector(
    id: impl Into<ElementId>,
    art: impl IntoElement,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    bound: bool,
    cx: &App,
) -> Button {
    let colors = Palette::current(cx).colors();
    let tone = rgb(colors.icon_button_foreground);
    let well = h_flex()
        .size(TARGET_ART)
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(TARGET_ART_RADIUS)
        .bg(rgb(colors.menu_picker_well))
        .child(art);
    let caption = div()
        .w_full()
        .truncate()
        .text_size(TARGET_SUBTITLE)
        .font_weight(tokens::INPUT_WEIGHT)
        .text_color(tone)
        .child(subtitle.into());
    let name = div()
        .w_full()
        .truncate()
        .text_size(TARGET_TITLE)
        .font_weight(FontWeight::BOLD)
        .text_color(cx.theme().foreground)
        .child(title.into());
    // A bound target leads with "install to" above the instance name; the
    // empty target leads with its state and explains it underneath.
    let lines = v_flex().min_w_0().flex_1().items_start();
    let lines = if bound {
        lines.child(caption).child(name)
    } else {
        lines.child(name).child(caption)
    };
    crate::secondary_button(id, false, cx)
        .flex_shrink_0()
        .max_w(TARGET_MAX_WIDTH)
        .h(SEARCH_HEIGHT)
        .rounded(SEARCH_RADIUS)
        .ps(tokens::SELECT_START, cx)
        .pe(tokens::BUTTON_START, cx)
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_2p5()
                .child(well)
                .child(lines)
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(tokens::SEGMENT_ICON_SIZE)
                        .flex_shrink_0()
                        .text_color(tone),
                ),
        )
}

/// Builds a section rule with its caption centred, as in the download dialog.
pub fn captioned_rule(caption: impl Into<SharedString>, cx: &App) -> Div {
    let colors = Palette::current(cx).colors();
    let line = || div().flex_1().h_px().bg(cx.theme().border);
    h_flex()
        .w_full()
        .gap_4()
        .child(line())
        .child(
            div()
                .flex_shrink_0()
                .text_size(tokens::CONTROL_TEXT)
                .font_weight(tokens::INPUT_WEIGHT)
                .text_color(rgb(colors.icon_button_foreground))
                .child(caption.into()),
        )
        .child(line())
}

/// Builds a full-width choice trigger with a leading icon, such as the game
/// version or loader in the download dialog.
pub fn choice_trigger(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let colors = Palette::current(cx).colors();
    let tone = rgb(colors.icon_button_foreground);
    crate::secondary_button(id, false, cx)
        .w_full()
        .h(CHOICE_HEIGHT)
        .rounded(CHOICE_RADIUS)
        .ps(CHOICE_START, cx)
        .pe(tokens::BUTTON_START, cx)
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .text_color(tone)
                .child(icon.into().size(KIND_ICON))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(KIND_TEXT)
                        .font_weight(FontWeight::BOLD)
                        .text_color(cx.theme().foreground)
                        .child(label.into()),
                )
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(tokens::SEGMENT_ICON_SIZE)
                        .text_color(tone),
                ),
        )
}

/// Builds a square action that saves one file.
pub fn file_action(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Button {
    let label = label.into();
    crate::secondary_button(id, false, cx)
        .size(FILE_ACTION)
        .rounded(CHOICE_RADIUS)
        .icon(crate::DesignIcon::Download)
        .accessibility_label(label.clone())
        .tooltip(label)
}

#[cfg(test)]
#[path = "../../../tests/frontend/ui/src/discover.rs"]
mod tests;
