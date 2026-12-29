// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared work surfaces and anchored menus.

use gpui_kit::{
    base::{POPUP_PRIORITY, Positioner, Presence, Transition, layer_priority},
    component::Colorize as _,
};

use crate::{
    ActiveTheme, AnyElement, App, BoxShadow, Div, ElementId, Hsla, IntoElement, Palette,
    ParentElement, Pixels, Styled, Window, deferred, px, rgb, rgba, tokens, v_flex,
};

const POPUP_GAP: Pixels = px(4.);
const WINDOW_MARGIN: Pixels = px(8.);

#[derive(Clone, Copy)]
pub struct DiscoverColors {
    pub background: Hsla,
    pub surface: Hsla,
    pub track: Hsla,
    pub title: Hsla,
    pub body: Hsla,
    pub metadata: Hsla,
    pub selected: Hsla,
    pub selected_text: Hsla,
}

impl DiscoverColors {
    pub fn current(cx: &App) -> Self {
        let theme = cx.theme();
        if theme.is_dark() {
            let surfaces = SurfaceLevels::current(cx);
            return Self {
                background: surfaces.floor,
                surface: surfaces.plate,
                track: theme.input,
                title: theme.foreground,
                body: theme.sidebar_foreground,
                metadata: theme.muted_foreground,
                selected: surfaces.accent_soft,
                selected_text: surfaces.accent_text,
            };
        }
        Self {
            background: rgb(0xEDF1F5).into(),
            surface: rgb(0xF5F8FA).into(),
            track: rgb(0xE6EBF0).into(),
            title: rgb(0x16202A).into(),
            body: rgb(0x4C5965).into(),
            metadata: rgb(0x808C97).into(),
            selected: rgb(0xFCEAF2).into(),
            selected_text: rgb(0xB9396F).into(),
        }
    }
}

/// Five elevation steps, from the page floor to floating overlays.
#[derive(Clone, Copy)]
pub struct SurfaceLevels {
    pub floor: Hsla,
    pub plate: Hsla,
    pub card: Hsla,
    pub raised: Hsla,
    pub overlay: Hsla,
    pub border: Hsla,
    pub accent_soft: Hsla,
    pub accent_text: Hsla,
    pub danger_text: Hsla,
}

impl SurfaceLevels {
    pub fn current(cx: &App) -> Self {
        let colors = Palette::current(cx).colors();
        Self {
            floor: cx.theme().background,
            plate: rgb(colors.plate).into(),
            card: rgb(colors.card).into(),
            raised: rgb(colors.toolbar).into(),
            overlay: rgb(colors.menu_bg).into(),
            border: cx.theme().border,
            accent_soft: rgb(colors.accent_soft).into(),
            accent_text: rgb(colors.accent_text).into(),
            danger_text: rgb(colors.danger_text).into(),
        }
    }

    /// The drop shadow under floating map controls.
    pub fn float_shadow(self, cx: &App) -> Vec<BoxShadow> {
        Palette::current(cx).colors().menu_elevation()
    }
}

// Spread draws the outline outside the surface without changing its layout.
fn shadow(color: u32, y: f32, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        spread_radius: px(spread),
        ..tokens::shadow_offset(color, px(y), px(blur / 2.), false)
    }
}

/// Panels resting on the workspace, including settings groups and instance cards.
pub fn panel_shadow(cx: &App) -> Vec<BoxShadow> {
    if cx.theme().is_dark() {
        vec![
            shadow(0xDEE2EC0D, 0., 0., 0.6),
            shadow(0x00000011, 3., 5., 0.),
            shadow(0x00000044, 10., 18., -8.),
        ]
    } else {
        vec![
            shadow(0x191A250F, 0., 0., 0.6),
            shadow(0x20223105, 2., 3., 0.),
            shadow(0x2022311A, 8., 14., -8.),
        ]
    }
}

/// Compact controls raised one step above their track or parent.
pub fn control_shadow(cx: &App) -> Vec<BoxShadow> {
    if cx.theme().is_dark() {
        vec![
            shadow(0xDEE2EC12, 0., 0., 0.6),
            shadow(0x00000022, 2., 4., 0.),
        ]
    } else {
        vec![
            shadow(0x14162410, 0., 0., 0.6),
            shadow(0x15192712, 1., 3., 0.),
        ]
    }
}

pub fn artwork_shadow(cx: &App) -> Vec<BoxShadow> {
    if cx.theme().is_dark() {
        vec![
            shadow(0x00000022, 2., 6., 0.),
            shadow(0x00000077, 5., 16., -5.),
        ]
    } else {
        vec![
            shadow(0x2215250F, 1., 3., 0.),
            shadow(0x1A102322, 4., 14., -4.),
        ]
    }
}

pub(crate) fn track_outline(cx: &App) -> Vec<BoxShadow> {
    let color = Palette::current(cx).colors().menu_separator;
    vec![shadow(color, 0., 0., 0.6)]
}

pub(crate) fn menu_surface(cx: &App) -> Div {
    v_flex()
        .rounded(tokens::POPUP_RADIUS)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .border_1()
        .border_color(cx.theme().border)
        .shadow(Palette::current(cx).colors().menu_elevation())
}

/// Animate the resolved gap so even a flipped popup moves away from its trigger.
pub(crate) fn anchored_menu(
    id: ElementId,
    positioner: Positioner,
    surface: impl Styled + IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let motion = cx.theme().motion_tokens();
    let duration = if window.last_input_was_keyboard() {
        motion.duration_instant
    } else {
        motion.duration_normal
    };
    let enter = Transition::new(duration).easing(motion.easing_enter.clone());
    let progress = Presence::new((id, "popup"), true)
        .transition(enter)
        .sample(window, cx)
        .progress;
    let popup = positioner
        .offset(POPUP_GAP * progress)
        .margin(WINDOW_MARGIN)
        .child(surface.opacity(progress));
    deferred(popup)
        .with_priority(layer_priority(POPUP_PRIORITY))
        .into_any_element()
}

pub(crate) fn choice_background(checked: bool, highlighted: bool, cx: &App) -> Option<Hsla> {
    let colors = Palette::current(cx).colors();
    if checked {
        let fill = Hsla::from(rgb(colors.menu_selected_bg));
        return Some(if highlighted {
            cx.theme().popover_foreground.mix_oklab(fill, 0.04)
        } else {
            fill
        });
    }
    highlighted.then(|| rgba(colors.menu_hover).into())
}
