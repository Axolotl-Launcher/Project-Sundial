// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{borrow::Cow, rc::Rc};

use crate::{ActiveTheme, App, Hsla, kit, palette_colors, rgb, tokens};
use gpui_kit::component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};

/// Latin and other non-CJK UI text uses Onest on every platform.
const PRIMARY_UI_FONT: &str = "Onest";

/// CJK glyphs missing from Onest fall back to the bundled Noto Sans SC.
const CJK_UI_FONT: &str = "Noto Sans SC";

/// Both families ship with every desktop build so the typography does not
/// depend on fonts installed on the host.
const BUNDLED_UI_FONTS: [(&str, &[u8]); 2] = [
    (PRIMARY_UI_FONT, include_bytes!("../assets/Onest.ttf")),
    (CJK_UI_FONT, include_bytes!("../assets/NotoSansSC.ttf")),
];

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

    /// Initialises every kit layer and installs this palette before rendering.
    pub fn install(self, cx: &mut App) {
        kit::init(cx);
        for (family, bytes) in BUNDLED_UI_FONTS {
            register_ui_font(cx, family, bytes);
        }
        self.apply(cx);
    }

    /// Applies this palette and refreshes existing windows without replacing their state.
    pub fn apply(self, cx: &mut App) {
        let registry = ThemeRegistry::global(cx);
        let base = match self {
            Self::Dark => registry.default_dark_theme(),
            Self::Light => registry.default_light_theme(),
        };
        let config = Rc::new(self.configure(base));
        Theme::update(cx, |theme| {
            theme.apply_config(&config);
            theme.motion.duration_normal = std::time::Duration::from_millis(200);
            theme.motion.distance_short = crate::rems(0.75);
            theme.motion.easing_enter = tokens::DECELERATE_MIN;
            theme.notification.width = tokens::TOAST_WIDTH;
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
            Self::Dark => "Axolotl Dark",
            Self::Light => "Axolotl Light",
        }
        .into();
        config.font_family = Some(PRIMARY_UI_FONT.into());
        config.radius = Some(8);
        config.radius_lg = Some(14);
        let colors = self.colors();
        let list = self.list_colors();
        let theme = &mut config.colors;
        theme.background = Some(colors.workspace.into());
        theme.title_bar = Some(colors.chrome().into());
        theme.title_bar_border = Some(colors.border.into());
        theme.sidebar = Some(colors.chrome().into());
        theme.sidebar_border = Some(colors.border.into());
        theme.sidebar_foreground = solid(colors.icon_button_foreground);
        theme.sidebar_accent = solid(colors.nav_selected);
        theme.sidebar_accent_foreground = Some(colors.foreground.into());
        theme.foreground = Some(colors.foreground.into());
        theme.muted = solid(colors.card);
        theme.muted_foreground = Some(colors.muted_text.into());
        theme.group_box = solid(colors.card);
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
        theme.tab_active = Some(colors.workspace.into());
        theme.tab_active_foreground = Some(colors.foreground.into());
        theme.tab_foreground = Some(colors.muted_text.into());
        theme.tab_bar_segmented = Some(colors.field().into());
        theme.switch = Some(colors.switch_track.into());
        theme.switch_thumb = Some(tokens::SWITCH_ON_THUMB.into());
        theme.popover = solid(colors.menu_bg);
        theme.popover_foreground = Some(colors.foreground.into());
        // Kit's deferred backdrop handles input. The shell animates Smoke below it.
        theme.overlay = Some("#00000000".into());
        theme.accent = solid(colors.menu_selected_bg);
        theme.accent_foreground = Some(colors.foreground.into());
        theme.success = solid(colors.teal);
        theme.success_foreground = Some(colors.workspace.into());
        theme.list = solid(list.odd);
        theme.list_even = solid(list.even);
        theme.list_active = solid(list.selected);
        theme.list_head = solid(colors.card);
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

fn register_ui_font(cx: &mut App, family: &str, bytes: &'static [u8]) {
    if let Err(error) = cx.text_system().add_fonts(vec![Cow::Borrowed(bytes)]) {
        tracing::warn!(%error, font = family, "failed to register the bundled UI font");
    }
}

/// Builds the shared UI font stack: Onest first, Noto Sans SC for CJK.
pub(crate) fn ui_font() -> crate::Font {
    crate::Font {
        family: PRIMARY_UI_FONT.into(),
        fallbacks: Some(crate::FontFallbacks::from_fonts(vec![CJK_UI_FONT.into()])),
        ..Default::default()
    }
}

/// Applies the UI font stack to the window surface for descendants that
/// inherit its text style. Detached popup roots apply [`ui_font`] themselves.
pub fn apply_root_font_stack(window: &mut crate::Window, cx: &mut App) {
    crate::kit::base::Root::update(window, cx, |root, _, _| {
        use crate::kit::Styled as _;
        let font = ui_font();
        let style = root.style();
        style.text.font_family = Some(font.family);
        style.text.font_fallbacks = font.fallbacks;
    });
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
