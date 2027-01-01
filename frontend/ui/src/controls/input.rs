// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use gpui_kit::base::LogicalStyledExt;

use crate::{
    ActiveTheme, AnyElement, App, Entity, Icon, IconName, Input, InputState, IntoElement, Palette,
    ParentElement, Styled, div, rgb, tokens,
};

#[derive(IntoElement)]
pub struct TextField {
    input: Input,
    focus: crate::FocusHandle,
    disabled: bool,
}

impl TextField {
    pub fn id(mut self, id: impl Into<crate::ElementId>) -> Self {
        self.input = self.input.id(id);
        self
    }

    pub fn aria_label(mut self, label: impl Into<crate::SharedString>) -> Self {
        self.input = self.input.aria_label(label);
        self
    }

    pub fn prefix(mut self, prefix: impl IntoElement) -> Self {
        self.input = self.input.prefix(prefix);
        self
    }

    pub fn suffix(mut self, suffix: impl IntoElement) -> Self {
        self.input = self.input.suffix(suffix);
        self
    }

    pub fn cleanable(mut self, cleanable: bool) -> Self {
        self.input = self.input.cleanable(cleanable);
        self
    }
}

impl Styled for TextField {
    fn style(&mut self) -> &mut crate::StyleRefinement {
        self.input.style()
    }
}

impl crate::RenderOnce for TextField {
    fn render(self, window: &mut crate::Window, cx: &mut App) -> impl IntoElement {
        if self.disabled {
            self.input
                .text_color(rgb(Palette::current(cx).colors().disabled))
        } else if self.focus.is_focused(window) {
            let theme = cx.theme();
            self.input
                .bg(if theme.is_dark() {
                    theme.secondary
                } else {
                    theme.background
                })
                .shadow(crate::surfaces::focus_shadows(cx))
        } else if cx.theme().is_dark() {
            crate::surfaces::highlight_control(self.input)
        } else {
            self.input
        }
    }
}

pub fn text_input(state: &Entity<InputState>, disabled: bool, cx: &App) -> TextField {
    use crate::Focusable as _;
    let input = Styled::h(
        Input::new(state).disabled(disabled).appearance(false),
        tokens::CONTROL_HEIGHT,
    )
    .ps(tokens::INPUT_START, cx)
    .pe(tokens::INPUT_END, cx)
    .gap(tokens::INPUT_GAP)
    .rounded_full()
    .text_size(tokens::CONTROL_TEXT)
    .line_height(tokens::CONTROL_LINE)
    .font_weight(tokens::INPUT_WEIGHT)
    .bg(Palette::current(cx).colors().recessed());
    TextField {
        input,
        focus: state.read(cx).focus_handle(cx),
        disabled,
    }
}

pub fn search_input(
    state: &Entity<InputState>,
    compact: bool,
    disabled: bool,
    cx: &App,
) -> TextField {
    let (height, text, icon) = if compact {
        (
            tokens::COMPACT_BUTTON_HEIGHT,
            tokens::SELECT_TEXT,
            tokens::MENU_SEARCH_ICON_SIZE,
        )
    } else {
        (
            tokens::CONTROL_HEIGHT,
            tokens::CONTROL_TEXT,
            tokens::MENU_ICON_SIZE,
        )
    };
    Styled::h(text_input(state, disabled, cx), height)
        .text_size(text)
        .prefix(
            Icon::new(IconName::Search)
                .size(icon)
                .text_color(rgb(Palette::current(cx).colors().auxiliary_icon)),
        )
}

pub(crate) fn menu_search_box(
    id: &'static str,
    state: &Entity<InputState>,
    cx: &App,
) -> AnyElement {
    div()
        .w_full()
        .flex_shrink_0()
        .px(tokens::MENU_SEARCH_INSET)
        .pt(tokens::MENU_SEARCH_INSET)
        .pb(tokens::MENU_SEARCH_GAP)
        .child(search_input(state, true, false, cx).id(id))
        .into_any_element()
}
