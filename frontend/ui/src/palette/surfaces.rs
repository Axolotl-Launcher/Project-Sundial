// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use gpui_kit::base::{POPUP_PRIORITY, Positioner, Presence, Transition, layer_priority};

use crate::{
    ActiveTheme, AnyElement, App, BoxShadow, Div, ElementId, Hsla, IntoElement, Palette,
    ParentElement, Pixels, Styled, Window, deferred, linear_color_stop, linear_gradient, px, rgb,
    rgba, tokens, v_flex,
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
        let surfaces = SurfaceLevels::current(cx);
        Self {
            background: surfaces.floor,
            surface: surfaces.plate,
            track: theme.secondary_hover,
            title: theme.foreground,
            body: theme.muted_foreground,
            metadata: theme.muted_foreground,
            selected: surfaces.accent_soft,
            selected_text: surfaces.accent_text,
        }
    }
}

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
        let colors = Palette::active(cx);
        Self {
            floor: cx.theme().background,
            plate: rgb(colors.plate).into(),
            card: rgb(colors.card).into(),
            raised: cx.theme().secondary,
            overlay: rgb(colors.menu_bg).into(),
            border: cx.theme().border,
            accent_soft: rgb(colors.accent_soft).into(),
            accent_text: rgb(colors.accent_text).into(),
            danger_text: rgb(colors.danger_text).into(),
        }
    }

    pub fn chrome(cx: &App, opacity: f32) -> crate::Background {
        let tint = cx.theme().sidebar.opacity(opacity);
        if !cx.theme().is_dark() {
            return tint.into();
        }
        let colors = Palette::active(cx);
        crate::linear_gradient(
            90.,
            crate::linear_color_stop(Hsla::from(rgb(colors.chrome_start)).opacity(opacity), 0.),
            crate::linear_color_stop(Hsla::from(rgb(colors.chrome_end)).opacity(opacity), 1.),
        )
    }

    pub fn menu_hover(checked: bool, cx: &App) -> Hsla {
        let colors = Palette::active(cx);
        if checked {
            rgb(colors.menu_selected_hover).into()
        } else {
            rgba(colors.menu_hover).into()
        }
    }

    pub fn float_shadow(self, cx: &App) -> Vec<BoxShadow> {
        Palette::current(cx).menu_elevation()
    }
}

pub(super) fn chrome_fill(highlight: f32) -> Hsla {
    Hsla::from(rgb(0xFFFFFF)).opacity(0.09 + 0.05 * highlight)
}

pub fn tile_surface<T: Styled + crate::ParentElement>(
    tile: T,
    radius: crate::Pixels,
    cx: &App,
) -> T {
    tile.rounded(radius)
        .bg(tile_background(false, 0., cx))
        .shadow(panel_shadow(cx))
        .children(crate::material::grain(radius, cx))
}

pub fn tile_hover(cx: &App) -> crate::Background {
    if cx.theme().is_dark() {
        tile_background(false, 1., cx)
    } else {
        cx.theme().secondary_hover.into()
    }
}

pub(crate) fn tile_background(selected: bool, hover: f32, cx: &App) -> crate::Background {
    use gpui_kit::component::Colorize as _;
    let colors = Palette::active(cx);
    let tint = |color| {
        let fill = Hsla::from(rgb(color));
        if hover > 0. {
            cx.theme().foreground.mix_oklab(fill, 0.045 * hover)
        } else {
            fill
        }
    };
    if selected {
        return tint(colors.project_selected).into();
    }
    if !cx.theme().is_dark() {
        return tint(colors.card).into();
    }
    linear_gradient(
        180.,
        linear_color_stop(tint(colors.card), 0.),
        linear_color_stop(tint(colors.preview_surface), 1.),
    )
}

pub(crate) fn focus_shadows(cx: &App) -> Vec<BoxShadow> {
    let band = |color, spread| BoxShadow::new(px(0.), px(0.), color).spread_radius(spread);
    vec![
        band(cx.theme().ring, tokens::FOCUS_WIDTH * 2.),
        band(cx.theme().background, tokens::FOCUS_WIDTH),
    ]
}

fn shadow(color: u32, y: f32, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        spread_radius: px(spread),
        ..tokens::shadow_offset(color, px(y), px(blur / 2.), false)
    }
}

fn inner_edges(edge: u32, top: u32) -> [BoxShadow; 2] {
    [
        tokens::shadow_offset(edge, px(0.), px(0.), true).spread_radius(px(1.)),
        tokens::shadow_offset(top, px(1.), px(0.), true),
    ]
}

impl Palette {
    pub(crate) fn menu_elevation(self) -> Vec<BoxShadow> {
        let elevation = shadow(self.colors().menu_shadow_far, 16., 40., 0.);
        match self {
            Self::Dark => {
                let [edge, top] = inner_edges(0xFFFFFF1C, 0xFFFFFF09);
                vec![elevation, edge, top]
            }
            Self::Light => vec![elevation, shadow(0x141C2514, 2., 6., 0.)],
        }
    }
}

pub(crate) fn control_edges() -> [BoxShadow; 2] {
    inner_edges(0xFFFFFF0A, 0xFFFFFF10)
}

pub(crate) fn highlight_control<T: Styled>(element: T) -> T {
    element.shadow(Vec::from(control_edges()))
}

pub fn panel_shadow(cx: &App) -> Vec<BoxShadow> {
    if cx.theme().is_dark() {
        Vec::from(inner_edges(0xFFFFFF12, 0xFFFFFF0E))
    } else {
        vec![
            shadow(0x141C250A, 1., 2., 0.),
            shadow(0x141C250F, 8., 24., 0.),
        ]
    }
}

pub fn control_shadow(cx: &App) -> Vec<BoxShadow> {
    if cx.theme().is_dark() {
        Vec::from(control_edges())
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

pub(crate) fn menu_surface(cx: &App) -> Div {
    v_flex()
        .rounded(tokens::POPUP_RADIUS)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .shadow(Palette::current(cx).menu_elevation())
        .children(crate::material::grain(tokens::POPUP_RADIUS, cx))
}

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

pub(crate) fn menu_check(disabled: bool, ink: Hsla, cx: &App) -> crate::Icon {
    crate::Icon::new(crate::IconName::Check)
        .size(tokens::MENU_CHECK_SIZE)
        .text_color(if disabled { ink } else { cx.theme().ring })
}

pub(crate) fn choice_background(checked: bool, highlighted: bool, cx: &App) -> Option<Hsla> {
    if highlighted {
        return Some(SurfaceLevels::menu_hover(checked, cx));
    }
    checked.then(|| rgb(Palette::active(cx).menu_selected_bg).into())
}
