// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::prelude::*;
use crate::surfaces::chrome_fill;
use crate::{ActiveTheme, App, Button, ButtonVariants, ElementId, FontWeight, px, rgba};

#[derive(Clone, Copy)]
pub enum Tone {
    Plain,
    Subtle,
    Chrome,
    Normal,
    Strong,
    Cover,
    Primary,
}

const LABEL_GAP: crate::Pixels = px(7.);
const LEADING_ICON: crate::Pixels = px(15.);
const BUTTON_INSET: crate::Pixels = px(12.);

pub fn icon_label_inset() -> crate::Pixels {
    BUTTON_INSET * 2. + LABEL_GAP + LEADING_ICON + px(2.)
}

pub fn button(id: impl Into<ElementId>, tone: Tone, cx: &App) -> Button {
    let button = match tone {
        Tone::Primary => return crate::primary_button(id, false, cx).icon_size(LEADING_ICON),
        Tone::Plain => Button::new(id)
            .ghost()
            .text_color(cx.theme().muted_foreground),
        Tone::Chrome if cx.theme().is_dark() => {
            let variant = gpui_kit::component::button::ButtonCustomVariant::new(cx)
                .color(chrome_fill(0.))
                .foreground(cx.theme().foreground)
                .hover(chrome_fill(1.))
                .active(chrome_fill(1.));
            Button::new(id)
                .custom(variant)
                .rounded(crate::tokens::CONTROL_RADIUS)
                .font_weight(FontWeight::MEDIUM)
        }
        Tone::Chrome | Tone::Subtle | Tone::Normal => {
            crate::secondary_button(id, false, cx).font_weight(FontWeight::MEDIUM)
        }
        Tone::Strong => crate::tonal_button(id, false, cx).when(cx.theme().is_dark(), |button| {
            button.icon_color(cx.theme().accent_foreground)
        }),
        Tone::Cover => {
            let fill = if cx.theme().is_dark() {
                0x171621C4
            } else {
                0xFFFFFFD9
            };
            let variant = gpui_kit::component::button::ButtonCustomVariant::new(cx)
                .color(rgba(fill).into())
                .foreground(cx.theme().foreground)
                .hover(cx.theme().secondary)
                .active(cx.theme().secondary_active);
            Button::new(id)
                .custom(variant)
                .rounded(crate::tokens::CONTROL_RADIUS)
                .font_weight(FontWeight::BOLD)
        }
    };
    button
        .h(crate::BUTTON_HEIGHT)
        .px(BUTTON_INSET)
        .content_gap(LABEL_GAP)
        .icon_size(LEADING_ICON)
}

pub fn icon_button(
    id: &'static str,
    icon: crate::DesignIcon,
    label: &'static str,
    cx: &App,
) -> Button {
    crate::controls::icon_action(
        button(id, Tone::Subtle, cx).px_0(),
        icon,
        label,
        (crate::BUTTON_HEIGHT, px(18.)),
        cx,
    )
    .flex_shrink_0()
    .debug_selector(move || id.into())
}

pub fn choice(id: impl Into<ElementId>, selected: bool, cx: &App) -> Button {
    button(id, if selected { Tone::Normal } else { Tone::Plain }, cx)
        .rounded(crate::tokens::CONTROL_RADIUS)
        .toggled(selected)
        .font_weight(if selected {
            FontWeight::BOLD
        } else {
            FontWeight::MEDIUM
        })
        .px_3()
}
