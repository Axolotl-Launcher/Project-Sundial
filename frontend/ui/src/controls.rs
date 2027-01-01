// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod button;
mod code;
mod file_picker;
mod input;
mod select;
mod toggle;
mod toolbar;
mod tooltip;

#[cfg(test)]
#[path = "../../../tests/frontend/ui/src/controls/accessibility.rs"]
mod tests;

pub use button::Button;
pub use code::{code_block, code_tag, field_row};
pub use file_picker::{choose_directory, choose_file, choose_save_path};
pub(crate) use input::menu_search_box;
pub use input::{TextField, search_input, text_input};
use select::SelectSurface;
pub use select::{Select, SelectEvent, SelectState};
pub use toggle::{CheckboxState, QuietSwitch, quiet_checkbox, quiet_row_checkbox};
pub use toolbar::{
    detail_header_surface, detail_header_title, detail_toolbar_surface, toolbar_divider,
    toolbar_surface,
};
pub use tooltip::quiet_tooltip;

use gpui_kit::{
    base::LogicalStyledExt, component::button::ButtonCustomVariant, prelude::FluentBuilder,
};

use crate::{
    ActiveTheme, App, ButtonVariants, Disableable, ElementId, Entity, Icon, IconName, Palette,
    Pixels, SelectDelegate, SelectItem, SharedString, Sizable, Size, Styled, px, rgb, rgba, tokens,
};

const LAUNCH_ICON: Pixels = px(14.);
const LAUNCH_SMALL_ICON: Pixels = px(13.);
const LAUNCH_SMALL_GAP: Pixels = px(5.);

pub fn primary_button(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    shape_action(Button::new(id).primary(), disabled, cx)
}

pub fn secondary_button(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    shape_action(Button::new(id).secondary(), disabled, cx).when(
        cx.theme().is_dark() && !disabled,
        crate::surfaces::highlight_control,
    )
}

pub fn compact_secondary_button(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    secondary_button(id, disabled, cx)
        .small()
        .h(tokens::SMALL_BUTTON_HEIGHT)
        .rounded(tokens::SMALL_BUTTON_RADIUS)
        .ps(tokens::SELECT_START, cx)
        .pe(tokens::BUTTON_START, cx)
        .font_weight(tokens::ACTION_WEIGHT)
}

pub fn launch_button(
    id: impl Into<ElementId>,
    emphasized: bool,
    compact: bool,
    disabled: bool,
    cx: &App,
) -> Button {
    action_with_emphasis(id, emphasized, disabled, cx)
        .h(if compact {
            tokens::SMALL_BUTTON_HEIGHT
        } else {
            tokens::COMPACT_BUTTON_HEIGHT
        })
        .when(compact, |button| {
            button
                .small()
                .rounded(tokens::SMALL_BUTTON_RADIUS)
                .ps(tokens::SELECT_START, cx)
                .pe(tokens::BUTTON_START, cx)
                .content_gap(LAUNCH_SMALL_GAP)
        })
        .icon_size(if compact {
            LAUNCH_SMALL_ICON
        } else {
            LAUNCH_ICON
        })
        .icon(IconName::Play)
}

pub fn add_button(id: impl Into<ElementId>, emphasized: bool, added: bool, cx: &App) -> Button {
    action_with_emphasis(id, emphasized && !added, added, cx)
        .font_weight(if added {
            tokens::SELECT_WEIGHT
        } else {
            tokens::ACTION_WEIGHT
        })
        .small()
        .h(tokens::SELECT_HEIGHT)
        .rounded(tokens::CONTROL_RADIUS)
        .icon(if added {
            IconName::Check
        } else {
            IconName::Plus
        })
}

pub fn play_button(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    primary_button(id, disabled, cx)
        .large()
        .h(tokens::PLAY_BUTTON_HEIGHT)
        .min_w(tokens::PLAY_BUTTON_WIDTH)
        .rounded(tokens::PLAY_BUTTON_RADIUS)
        .icon(IconName::Play)
}

fn action_with_emphasis(
    id: impl Into<ElementId>,
    emphasized: bool,
    disabled: bool,
    cx: &App,
) -> Button {
    if emphasized {
        primary_button(id, disabled, cx)
    } else {
        secondary_button(id, disabled, cx)
            .font_weight(tokens::ACTION_WEIGHT)
            .icon_color(cx.theme().foreground)
    }
}

pub fn prepend_icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    disabled: bool,
    cx: &App,
) -> Button {
    primary_button(id, disabled, cx).icon(icon.into())
}

pub fn menu_option(id: impl Into<ElementId>, selected: bool, cx: &App) -> Button {
    let fill =
        crate::surfaces::choice_background(selected, false, cx).unwrap_or(cx.theme().transparent);
    let hover = crate::SurfaceLevels::menu_hover(selected, cx);
    let ink = if selected && cx.theme().is_dark() {
        cx.theme().accent_foreground
    } else {
        cx.theme().popover_foreground
    };
    let variant = ButtonCustomVariant::new(cx)
        .color(fill)
        .foreground(ink)
        .hover(hover)
        .active(hover);
    Button::new(id)
        .custom(variant)
        .h(tokens::CONTROL_HEIGHT)
        .w_full()
        .px(tokens::MENU_ITEM_INSET)
        .rounded(tokens::MENU_ITEM_RADIUS)
        .font_weight(if selected {
            tokens::ACTION_WEIGHT
        } else {
            tokens::INPUT_WEIGHT
        })
}

pub fn tonal_button(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    shape_action(Button::new(id).custom(soft_variant(cx)), disabled, cx)
        .font_weight(tokens::SELECT_WEIGHT)
}

fn soft_variant(cx: &App) -> ButtonCustomVariant {
    let colors = Palette::current(cx).colors();
    let fill: crate::Hsla = rgb(colors.accent_soft).into();
    let hover: crate::Hsla = rgb(colors.accent_soft_hover).into();
    let active: crate::Hsla = rgb(colors.accent_soft_active).into();
    ButtonCustomVariant::new(cx)
        .color(fill)
        .foreground(rgb(colors.accent_text).into())
        .hover(hover)
        .active(active)
}

pub fn glass_button(id: impl Into<ElementId>, cx: &App) -> Button {
    let colors = Palette::current(cx).colors();
    let fill = rgba(colors.glass).into();
    let style = ButtonCustomVariant::new(cx)
        .color(fill)
        .foreground(cx.theme().foreground)
        .hover(cx.theme().secondary)
        .active(fill);
    shape_action(Button::new(id).small().custom(style), false, cx)
        .bg(fill)
        .h(tokens::GLASS_HEIGHT)
        .rounded(tokens::GLASS_RADIUS)
        .shadow(colors.glass_elevation())
}

pub fn outlined_button(id: impl Into<ElementId>, disabled: bool, cx: &App) -> Button {
    shape_action(Button::new(id).primary().outline(), disabled, cx)
}

pub fn square_icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &App,
) -> Button {
    let colors = Palette::current(cx).colors();
    let hover = rgba(colors.icon_button_hover).into();
    let active = rgba(colors.icon_button_active).into();
    let style = if selected {
        soft_variant(cx)
    } else {
        ButtonCustomVariant::new(cx)
            .color(cx.theme().secondary)
            .foreground(cx.theme().foreground)
            .hover(hover)
            .active(active)
    };
    icon_action(
        Button::new(id).custom(style),
        icon,
        label,
        (tokens::COMPACT_BUTTON_HEIGHT, tokens::MENU_ICON_SIZE),
        cx,
    )
    .toggled(selected)
    .when(
        cx.theme().is_dark() && !selected,
        crate::surfaces::highlight_control,
    )
}

pub fn filled_icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    compact: bool,
    cx: &App,
) -> Button {
    let side = if compact {
        tokens::SMALL_BUTTON_HEIGHT
    } else {
        tokens::COMPACT_BUTTON_HEIGHT
    };
    icon_action(
        secondary_button(id, false, cx),
        icon,
        label,
        (side, tokens::SEGMENT_ICON_SIZE),
        cx,
    )
}

const KIT_ICON_SCALE: f32 = 0.75;

pub(crate) fn icon_action(
    button: Button,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    (side, glyph): (Pixels, Pixels),
    cx: &App,
) -> Button {
    let label = label.into();
    button
        .with_size(Size::Size(glyph * KIT_ICON_SCALE.recip()))
        .rounded(tokens::SMALL_BUTTON_RADIUS)
        .size(side)
        .ps(px(0.), cx)
        .pe(px(0.), cx)
        .icon(icon.into())
        .accessibility_label(label.clone())
        .tooltip(label)
}

fn shape_action(button: Button, disabled: bool, cx: &App) -> Button {
    button
        .disabled(disabled)
        .h(tokens::ACTION_HEIGHT)
        .line_height(tokens::CONTROL_LINE)
        .ps(tokens::BUTTON_START, cx)
        .pe(tokens::BUTTON_END, cx)
        .rounded(tokens::ACTION_RADIUS)
        .font_weight(tokens::ACTION_WEIGHT)
}

pub fn compact_select<D>(state: &Entity<SelectState<D>>, disabled: bool, cx: &App) -> Select<D>
where
    D: SelectDelegate + 'static,
    <D::Item as SelectItem>::Value: Clone + PartialEq,
{
    styled_select(state, SelectSurface::Toolbar, disabled, cx)
}

pub fn active_select<D>(state: &Entity<SelectState<D>>, disabled: bool, cx: &App) -> Select<D>
where
    D: SelectDelegate + 'static,
    <D::Item as SelectItem>::Value: Clone + PartialEq,
{
    styled_select(state, SelectSurface::Filtered, disabled, cx)
}

fn styled_select<D>(
    state: &Entity<SelectState<D>>,
    surface: SelectSurface,
    disabled: bool,
    cx: &App,
) -> Select<D>
where
    D: SelectDelegate + 'static,
    <D::Item as SelectItem>::Value: Clone + PartialEq,
{
    Select::new(state)
        .surface(surface)
        .disabled(disabled)
        .small()
        .h(tokens::SELECT_HEIGHT)
        .ps(tokens::SELECT_START, cx)
        .pe(tokens::SELECT_END, cx)
        .rounded(tokens::CONTROL_RADIUS)
        .text_size(tokens::SELECT_TEXT)
        .line_height(tokens::SELECT_LINE)
        .font_weight(tokens::SELECT_WEIGHT)
}

pub fn active_filter_button(id: impl Into<ElementId>, icon: impl Into<Icon>, cx: &App) -> Button {
    let colors = Palette::current(cx).colors();
    Button::new(id)
        .custom(soft_variant(cx))
        .small()
        .h(tokens::SELECT_HEIGHT)
        .ps(tokens::SELECT_END, cx)
        .pe(tokens::SELECT_START, cx)
        .rounded(tokens::CONTROL_RADIUS)
        .text_size(tokens::SELECT_TEXT)
        .line_height(tokens::SELECT_LINE)
        .font_weight(tokens::SELECT_WEIGHT)
        .icon(icon.into().text_color(rgb(colors.accent_text)))
}

pub fn filter_button(id: impl Into<ElementId>, icon: impl Into<Icon>, cx: &App) -> Button {
    let colors = Palette::current(cx).colors();
    secondary_button(id, false, cx)
        .small()
        .h(tokens::SELECT_HEIGHT)
        .ps(tokens::SELECT_END, cx)
        .pe(tokens::SELECT_START, cx)
        .text_size(tokens::SELECT_TEXT)
        .line_height(tokens::SELECT_LINE)
        .icon(icon.into().text_color(rgb(if cx.theme().is_dark() {
            colors.auxiliary_icon
        } else {
            colors.icon_button_foreground
        })))
}
