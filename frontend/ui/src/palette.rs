// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{borrow::Cow, io, rc::Rc};

use crate::{
    ActiveTheme, App, Hsla, SharedString, fonts, kit, motion_tokens, palette_colors, rgb, rgba,
    tokens,
};
use gpui_kit::component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};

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

    pub fn install(self, cx: &mut App) {
        kit::init(cx);
        self.apply(cx);
    }

    pub fn install_with_fonts(
        self,
        cx: &mut App,
        faces: io::Result<impl Iterator<Item = io::Result<Vec<u8>>> + Send + 'static>,
    ) -> kit::Task<()> {
        kit::init(cx);
        cx.spawn(async move |cx| {
            let registered = register_fonts(cx, faces).await;
            cx.update(|cx| self.finish_install(cx, registered));
        })
    }

    fn finish_install(self, cx: &mut App, registered: kit::Result<()>) {
        let family = match registered {
            Ok(()) => fonts::FAMILY.into(),
            Err(error) => {
                tracing::warn!(%error, "could not load the bundled UI fonts, keeping the platform font");
                cx.theme().font_family.clone()
            }
        };
        self.apply_with_font(cx, family);
    }

    pub fn apply(self, cx: &mut App) {
        self.apply_with_font(cx, cx.theme().font_family.clone());
    }

    fn apply_with_font(self, cx: &mut App, family: SharedString) {
        let registry = ThemeRegistry::global(cx);
        let base = match self {
            Self::Dark => registry.default_dark_theme(),
            Self::Light => registry.default_light_theme(),
        };
        let mut config = self.configure(base, self.resolved(cx), self.rows(cx));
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

    pub(crate) fn supporting_icon(self) -> Hsla {
        let colors = self.colors();
        rgb(match self {
            Self::Dark => colors.auxiliary_icon,
            Self::Light => colors.icon_button_foreground,
        })
        .into()
    }

    pub(super) fn list_colors(self) -> &'static tokens::list::ListColors {
        match self {
            Self::Dark => &tokens::list::DARK,
            Self::Light => &tokens::list::LIGHT,
        }
    }

    fn configure(
        self,
        base: &ThemeConfig,
        colors: &palette_colors::Colors,
        list: &tokens::list::ListColors,
    ) -> ThemeConfig {
        let mut config = base.clone();
        config.name = match self {
            Self::Dark => "Axolotl Dark",
            Self::Light => "Axolotl Light",
        }
        .into();
        config.shadow = Some(false);
        config.radius = Some(8);
        config.radius_lg = Some(14);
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
        theme.ring = solid(colors.focus);
        theme.selection = Some(format!("#{:06x}55", colors.accent_text).into());
        theme.link = solid(colors.accent_text);
        theme.link_hover = theme.link.clone();
        theme.link_active = theme.link.clone();
        theme.progress_bar = theme.ring.clone();
        theme.primary = solid(colors.primary);
        theme.primary_foreground = Some(colors.on_primary.into());
        theme.primary_hover = solid(colors.primary_hover);
        theme.primary_active = solid(colors.primary_active);
        theme.button_primary = None;
        theme.button_primary_foreground = None;
        theme.button_primary_hover = None;
        theme.button_primary_active = None;
        theme.button = solid(colors.secondary);
        theme.button_foreground = Some(colors.foreground.into());
        theme.button_hover = solid(colors.secondary_hover);
        theme.button_active = solid(colors.secondary_active);
        theme.secondary = solid(colors.secondary);
        theme.secondary_foreground = Some(colors.foreground.into());
        theme.secondary_hover = solid(colors.secondary_hover);
        theme.secondary_active = solid(colors.secondary_active);
        theme.button_secondary = None;
        theme.button_secondary_foreground = None;
        theme.button_secondary_hover = None;
        theme.button_secondary_active = None;
        self.configure_surfaces(&mut config, colors, list);
        config
    }

    fn configure_surfaces(
        &self,
        config: &mut ThemeConfig,
        colors: &palette_colors::Colors,
        list: &tokens::list::ListColors,
    ) {
        let theme = &mut config.colors;
        theme.tab_bar = solid(colors.sidebar);
        theme.tab_active = theme.background.clone();
        theme.tab_active_foreground = Some(colors.foreground.into());
        theme.tab_foreground = Some(colors.muted_text.into());
        theme.tab_bar_segmented = solid(colors.menu_picker_well);
        theme.switch = Some(colors.switch_track.into());
        theme.switch_thumb = Some(tokens::SWITCH_ON_THUMB.into());
        theme.popover = solid(colors.menu_bg);
        theme.popover_foreground = Some(colors.foreground.into());
        theme.overlay = Some("#00000000".into());
        theme.accent = solid(colors.accent_soft);
        theme.accent_foreground = solid(colors.accent_text);
        theme.danger = solid(colors.danger_text);
        theme.danger_foreground = solid(colors.danger_fill);
        theme.button_danger = solid(colors.danger_fill);
        theme.button_danger_foreground = solid(colors.danger_text);
        theme.button_danger_hover = solid(match self {
            Self::Dark => 0x592925,
            Self::Light => 0xFBDCDC,
        });
        theme.button_danger_active = solid(match self {
            Self::Dark => 0x68312D,
            Self::Light => 0xF9CECE,
        });
        theme.warning = solid(colors.amber);
        theme.warning_foreground = solid(colors.amber_fill >> 8);
        theme.success = solid(colors.teal);
        theme.success_foreground = solid(colors.on_teal);
        theme.list = solid(list.odd);
        theme.list_even = solid(list.even);
        theme.list_active = solid(list.selected);
        theme.list_head = solid(colors.pane);
        theme.list_hover = solid(colors.secondary_hover);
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

async fn register_fonts(
    cx: &kit::AsyncApp,
    faces: io::Result<impl Iterator<Item = io::Result<Vec<u8>>> + Send + 'static>,
) -> kit::Result<()> {
    let mut faces = faces?;
    loop {
        let (remaining, face) = cx
            .background_executor()
            .spawn(async move {
                let face = faces.next();
                (faces, face)
            })
            .await;
        let Some(face) = face else {
            return Ok(());
        };
        let bytes = face?;
        cx.update(|cx| cx.text_system().add_fonts(vec![Cow::Owned(bytes)]))?;
        faces = remaining;
    }
}

fn solid(color: u32) -> Option<crate::SharedString> {
    Some(format!("#{color:06x}").into())
}

pub fn cover_fallback_background(cx: &App) -> [u8; 3] {
    let color = Palette::active(cx).project_cover;
    [
        ((color >> 16) & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        (color & 0xff) as u8,
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoticeColors {
    pub foreground: Hsla,
    pub border: Hsla,
    pub fill: Hsla,
}

pub fn warning_notice_colors(cx: &App) -> NoticeColors {
    let colors = Palette::active(cx);
    NoticeColors {
        foreground: rgb(colors.amber).into(),
        border: rgb(colors.amber).into(),
        fill: rgba(colors.amber_fill).into(),
    }
}

pub(crate) fn overlay_surface(cx: &App) -> Hsla {
    rgb(Palette::active(cx).surface).into()
}

pub(crate) fn overlay_border(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        cx.theme().transparent
    } else {
        cx.theme().border
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/ui/src/palette.rs"]
mod tests;
