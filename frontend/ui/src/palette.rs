// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{borrow::Cow, io, rc::Rc};

use crate::{
    ActiveTheme, App, Hsla, SharedString, fonts, kit, motion_tokens, palette_colors, rgb, rgba,
    tokens,
};
use gpui_kit::component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};

/// Axolotl's desktop appearance modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Dark,
    Light,
}

impl Palette {
    pub fn mode(self) -> ThemeMode {
        match self {
            Self::Dark => ThemeMode::Dark,
            Self::Light => ThemeMode::Light,
        }
    }

    /// Initialises Kit with the platform font for views that do not need bundled faces.
    pub fn install(self, cx: &mut App) {
        kit::init(cx);
        self.apply(cx);
    }

    /// Both the main and relocation windows inherit these faces on their first draw.
    pub fn install_with_fonts(self, cx: &mut App, faces: io::Result<Vec<Vec<u8>>>) {
        kit::init(cx);
        let registered = faces.map_err(Into::into).and_then(|fonts| {
            cx.text_system()
                .add_fonts(fonts.into_iter().map(Cow::Owned).collect())
        });
        let family = match registered {
            Ok(()) => fonts::FAMILY.into(),
            Err(error) => {
                tracing::warn!(%error, "could not load the bundled UI fonts, keeping the platform font");
                cx.theme().font_family.clone()
            }
        };
        self.apply_with_font(cx, family);
    }

    /// Applies this palette and refreshes existing windows without replacing their state.
    pub fn apply(self, cx: &mut App) {
        self.apply_with_font(cx, cx.theme().font_family.clone());
    }

    fn apply_with_font(self, cx: &mut App, family: SharedString) {
        let registry = ThemeRegistry::global(cx);
        let base = match self {
            Self::Dark => registry.default_dark_theme(),
            Self::Light => registry.default_light_theme(),
        };
        let mut config = self.configure(base);
        config.font_family = Some(family);
        let config = Rc::new(config);
        Theme::update(cx, |theme| {
            theme.apply_config(&config);
            theme.motion.duration_fast = motion_tokens::HOVER_DURATION;
            theme.motion.duration_normal = motion_tokens::PAGE_SLIDE;
            theme.motion.duration_slow = motion_tokens::HORIZONTAL_SLIDE;
            theme.motion.distance_short = crate::rems(0.75);
            theme.motion.easing_enter = motion_tokens::DECELERATE_MIN;
            theme.motion.easing_exit = motion_tokens::EASY_EASE;
            theme.motion.easing_move = motion_tokens::EASE_MOVE;
            theme.notification.width = tokens::TOAST_WIDTH;
            theme.notification.placement = crate::Anchor::BottomRight;
            theme.notification.max_items = 3;
        });
    }

    pub(super) fn current(cx: &App) -> Self {
        if cx.theme().is_dark() {
            Self::Dark
        } else {
            Self::Light
        }
    }

    pub(super) fn colors(self) -> &'static palette_colors::Colors {
        match self {
            Self::Dark => &palette_colors::DARK,
            Self::Light => &palette_colors::LIGHT,
        }
    }

    pub(super) fn list_colors(self) -> &'static tokens::list::ListColors {
        match self {
            Self::Dark => &tokens::list::DARK,
            Self::Light => &tokens::list::LIGHT,
        }
    }

    fn configure(self, base: &ThemeConfig) -> ThemeConfig {
        let mut config = base.clone();
        config.name = match self {
            Self::Dark => "Axolotl-2.0 Dark",
            Self::Light => "Axolotl-2.0 Light",
        }
        .into();
        config.radius = Some(8);
        config.radius_lg = Some(14);
        let colors = self.colors();
        let list = self.list_colors();
        let theme = &mut config.colors;
        theme.background = solid(colors.workspace);
        theme.title_bar = solid(colors.sidebar);
        theme.title_bar_border = solid(colors.panel_edge);
        theme.sidebar = theme.title_bar.clone();
        theme.sidebar_border = solid(colors.panel_edge);
        theme.sidebar_foreground = solid(colors.icon_button_foreground);
        theme.sidebar_accent = solid(colors.nav_selected);
        theme.sidebar_accent_foreground = solid(colors.accent_text);
        theme.foreground = Some(colors.foreground.into());
        theme.muted = solid(colors.tag);
        theme.muted_foreground = Some(colors.muted_text.into());
        theme.group_box = solid(colors.pane);
        theme.group_box_foreground = Some(colors.foreground.into());
        theme.group_box_title_foreground = Some(colors.foreground.into());
        theme.border = Some(colors.border.into());
        theme.input = Some(colors.control_border.into());
        theme.ring = Some(colors.focus.into());
        theme.selection = Some(format!("#{:06x}55", colors.accent_text).into());
        theme.link = solid(colors.accent_text);
        theme.primary = Some(colors.primary.into());
        theme.primary_foreground = Some(colors.on_primary.into());
        theme.primary_hover = Some(colors.primary_hover.into());
        theme.primary_active = Some(colors.primary_active.into());
        theme.button_primary = None;
        theme.button_primary_foreground = None;
        theme.button_primary_hover = None;
        theme.button_primary_active = None;
        // Buttons built straight from Kit take the Quiet secondary surface.
        theme.button = Some(colors.secondary.into());
        theme.button_foreground = Some(colors.foreground.into());
        theme.button_hover = Some(colors.secondary_hover.into());
        theme.button_active = Some(colors.secondary_active.into());
        theme.secondary = Some(colors.secondary.into());
        theme.secondary_foreground = Some(colors.foreground.into());
        theme.secondary_hover = Some(colors.secondary_hover.into());
        theme.secondary_active = Some(colors.secondary_active.into());
        theme.button_secondary = None;
        theme.button_secondary_foreground = None;
        theme.button_secondary_hover = None;
        theme.button_secondary_active = None;
        self.configure_surfaces(&mut config, list);
        config
    }

    fn configure_surfaces(&self, config: &mut ThemeConfig, list: &tokens::list::ListColors) {
        let colors = self.colors();
        let theme = &mut config.colors;
        theme.tab_bar = Some(colors.chrome().into());
        theme.tab_active = theme.background.clone();
        theme.tab_active_foreground = Some(colors.foreground.into());
        theme.tab_foreground = Some(colors.muted_text.into());
        theme.tab_bar_segmented = solid(colors.menu_picker_well);
        theme.switch = Some(colors.switch_track.into());
        theme.switch_thumb = Some(tokens::SWITCH_ON_THUMB.into());
        theme.popover = solid(colors.menu_bg);
        theme.popover_foreground = Some(colors.foreground.into());
        // Kit's deferred backdrop handles input. The shell animates Smoke below it.
        theme.overlay = Some("#00000000".into());
        theme.accent = solid(colors.menu_selected_bg);
        theme.accent_foreground = Some(colors.foreground.into());
        theme.success = solid(colors.teal);
        theme.success_foreground = solid(colors.on_teal);
        theme.list = solid(list.odd);
        theme.list_even = solid(list.even);
        theme.list_active = solid(list.selected);
        theme.list_head = solid(colors.pane);
        theme.list_hover = Some(colors.secondary_hover.into());
        theme.list_active_border = Some(colors.border.into());
        theme.table = theme.list.clone();
        theme.table_even = theme.list_even.clone();
        theme.table_active = theme.list_active.clone();
        theme.table_hover = theme.list_hover.clone();
        theme.table_head = theme.list_head.clone();
        theme.table_active_border = theme.list_active_border.clone();
        theme.table_row_border = Some(colors.border.into());
    }
}

fn solid(color: u32) -> Option<crate::SharedString> {
    Some(format!("#{color:06x}").into())
}

/// Opaque background behind missing-cover fallbacks, as RGB bytes.
/// Blurred icon backdrops flatten transparent pixels over this color.
pub fn cover_fallback_background(cx: &App) -> [u8; 3] {
    let color = Palette::current(cx).colors().project_cover;
    [
        ((color >> 16) & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        (color & 0xff) as u8,
    ]
}

/// Palette roles for a warning notice surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoticeColors {
    pub foreground: Hsla,
    pub border: Hsla,
    pub fill: Hsla,
}

/// Warning notice roles from the active palette.
pub fn warning_notice_colors(cx: &App) -> NoticeColors {
    let colors = Palette::current(cx).colors();
    NoticeColors {
        foreground: rgb(colors.amber).into(),
        border: rgb(colors.amber).into(),
        fill: rgba(colors.amber_fill).into(),
    }
}

pub(crate) fn overlay_surface(cx: &App) -> Hsla {
    rgb(Palette::current(cx).colors().surface).into()
}

pub(crate) fn overlay_border(cx: &App) -> Hsla {
    cx.theme().border
}

#[cfg(test)]
#[path = "../../../tests/frontend/ui/src/palette.rs"]
mod tests;
