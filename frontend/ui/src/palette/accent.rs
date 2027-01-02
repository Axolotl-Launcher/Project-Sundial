// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    ActiveTheme, App, Global, Hsla, Rgba,
    palette_colors::{self, Colors},
    rgb,
    tokens::{self, list::ListColors},
};
use gpui_kit::component::{Colorize as _, theme::oklch};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Dark,
    Light,
}

const WHITE: u32 = 0xFFFFFF;
const BUTTON_CONTRAST: f32 = 4.5;
const LABEL_CONTRAST: f32 = 7.;
const FOCUS_CONTRAST: f32 = 3.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    pub rgb: [u8; 3],
    pub atmosphere: bool,
}

impl Default for Accent {
    fn default() -> Self {
        let [_, r, g, b] = crate::palette_colors::DARK.primary.to_be_bytes();
        Self {
            rgb: [r, g, b],
            atmosphere: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccentPreview {
    pub button: u32,
    pub label: u32,
    pub selected: u32,
    pub indicator: u32,
    pub card: u32,
    pub sidebar: u32,
}

impl AccentPreview {
    pub fn current(cx: &App) -> Self {
        Self::from_colors(Palette::active(cx))
    }

    fn from_colors(colors: &Colors) -> Self {
        Self {
            button: colors.primary,
            label: colors.accent_text,
            selected: colors.accent_soft,
            indicator: colors.focus,
            card: colors.card,
            sidebar: colors.sidebar,
        }
    }
}

struct PalettePair {
    accent: Accent,
    dark: Scheme,
    light: Scheme,
}

impl Global for PalettePair {}

pub(crate) struct Scheme {
    pub(crate) colors: Colors,
    pub(crate) list: ListColors,
}

impl Accent {
    pub fn preview(self, mode: Palette) -> AccentPreview {
        AccentPreview::from_colors(&self.scheme(mode).colors)
    }

    pub fn swatch_ink(self) -> u32 {
        let [r, g, b] = self.rgb;
        if contrast(u32::from_be_bytes([0, r, g, b]), WHITE) >= BUTTON_CONTRAST {
            WHITE
        } else {
            0
        }
    }

    pub fn install(self, cx: &mut App) -> bool {
        if cx
            .try_global::<PalettePair>()
            .is_some_and(|pair| pair.accent == self)
        {
            return false;
        }
        cx.set_global(PalettePair {
            accent: self,
            dark: self.scheme(Palette::Dark),
            light: self.scheme(Palette::Light),
        });
        true
    }

    fn scheme(self, mode: Palette) -> Scheme {
        let mut colors = mode.colors().clone();
        let mut list = mode.list_colors().clone();
        let [r, g, b] = self.rgb;
        let seed = Tone::from_rgb(u32::from_be_bytes([0, r, g, b]));
        if self.atmosphere {
            tint_surfaces(&mut colors, &mut list, seed, mode);
        }
        if self.rgb != Self::default().rgb {
            seed.apply(mode, &mut colors);
            list.selected = colors.accent_soft;
        }
        Scheme { colors, list }
    }
}

impl Palette {
    pub fn current(cx: &App) -> Self {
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

    fn scheme(self, cx: &App) -> Option<&Scheme> {
        let pair = cx.try_global::<PalettePair>()?;
        Some(match self {
            Self::Dark => &pair.dark,
            Self::Light => &pair.light,
        })
    }

    pub(crate) fn resolved(self, cx: &App) -> &Colors {
        self.scheme(cx)
            .map_or(self.colors(), |scheme| &scheme.colors)
    }

    pub(crate) fn active(cx: &App) -> &Colors {
        Self::current(cx).resolved(cx)
    }

    pub(crate) fn rows(self, cx: &App) -> &ListColors {
        self.scheme(cx)
            .map_or(self.list_colors(), |scheme| &scheme.list)
    }
}

fn linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(color: u32) -> f32 {
    let Rgba { r, g, b, .. } = rgb(color);
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

fn contrast(first: u32, second: u32) -> f32 {
    let a = luminance(first);
    let b = luminance(second);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn packed(color: Hsla) -> u32 {
    let pixel = color.to_rgb();
    let byte = |channel: f32| (channel * 255.).round() as u8;
    u32::from_be_bytes([0, byte(pixel.r), byte(pixel.g), byte(pixel.b)])
}

#[derive(Clone, Copy)]
struct Tone {
    lightness: f32,
    chroma: f32,
    hue: f32,
}

impl Tone {
    fn from_rgb(color: u32) -> Self {
        let pixel = rgb(color);
        let [red, green, blue] = [pixel.r, pixel.g, pixel.b].map(linear);
        let long = (0.412_221_46 * red + 0.536_332_55 * green + 0.051_445_995 * blue).cbrt();
        let medium = (0.211_903_5 * red + 0.680_699_5 * green + 0.107_396_96 * blue).cbrt();
        let short = (0.088_302_46 * red + 0.281_718_85 * green + 0.629_978_7 * blue).cbrt();
        let a = 1.977_998_5 * long - 2.428_592_2 * medium + 0.450_593_7 * short;
        let b = 0.025_904_037 * long + 0.782_771_77 * medium - 0.808_675_77 * short;
        Self {
            lightness: 0.210_454_26 * long + 0.793_617_8 * medium - 0.004_072_047 * short,
            chroma: a.hypot(b).min(0.22),
            hue: b.atan2(a).to_degrees(),
        }
    }

    fn shade(self, lightness: f32, strength: f32) -> u32 {
        packed(oklch(lightness, self.chroma * strength, self.hue))
    }

    fn readable(
        self,
        start: f32,
        strength: f32,
        lighter: bool,
        backgrounds: &[u32],
        ratio: f32,
    ) -> (u32, f32) {
        let (step, fallback) = if lighter { (0.01, WHITE) } else { (-0.01, 0) };
        let mut lightness = start;
        loop {
            let ink = self.shade(lightness, strength);
            let readable = backgrounds.iter().all(|&base| contrast(ink, base) >= ratio);
            match (readable, lightness) {
                (true, _) => return (ink, lightness),
                (false, 0. | 1.) => return (fallback, lightness),
                _ => lightness = (lightness + step).clamp(0., 1.),
            }
        }
    }

    fn apply(self, mode: Palette, colors: &mut Colors) {
        let dark = mode == Palette::Dark;
        let base = self.lightness.clamp(0.48, 0.61);
        let (button, l) = self.readable(base, 1., false, &[WHITE], BUTTON_CONTRAST);
        colors.primary = button;
        colors.primary_hover = self.shade(l - 0.035, 0.94);
        colors.primary_active = self.shade(l - 0.075, 0.87);
        let (soft, step) = if dark { (0.31, 0.045) } else { (0.95, -0.028) };
        let strength = if dark { 0.39 } else { 0.18 };
        colors.accent_soft = self.shade(soft, strength);
        colors.accent_soft_hover = self.shade(soft + step, strength * 1.12);
        colors.accent_soft_active = self.shade(soft + step * 2., strength * 1.23);
        colors.project_selected = colors.accent_soft;
        colors.nav_selected = colors.accent_soft;
        if dark {
            colors.menu_selected_bg = colors.accent_soft;
        } else {
            colors.menu_selected_hover = colors.accent_soft;
        }
        let surfaces = [
            colors.workspace,
            colors.card,
            colors.menu_bg,
            colors.menu_hover >> 8,
            colors.accent_soft,
            colors.accent_soft_hover,
            colors.accent_soft_active,
            colors.secondary,
            colors.secondary_hover,
            colors.sidebar,
            colors.progress_track,
        ];
        colors.accent_text = self
            .readable(
                if dark { 0.86 } else { 0.42 },
                0.6,
                dark,
                &surfaces,
                LABEL_CONTRAST,
            )
            .0;
        colors.focus = self
            .readable(
                if dark { 0.73 } else { 0.62 },
                0.86,
                dark,
                &surfaces,
                FOCUS_CONTRAST,
            )
            .0;
    }
}

fn tint_surfaces(c: &mut Colors, rows: &mut ListColors, seed: Tone, mode: Palette) {
    let tint = |value: u32, amount| {
        let l = Tone::from_rgb(value).lightness.clamp(0.18, 0.94);
        let target = oklch(l, seed.chroma.min(0.13), seed.hue);
        packed(target.mix_oklab(rgb(value).into(), amount))
    };
    c.workspace = tint(c.workspace, 0.05);
    c.page_light = tint(c.page_light, 0.05);
    c.plate = tint(c.plate, 0.05);
    c.pane = tint(c.pane, 0.05);
    c.card = tint(c.card, 0.08);
    c.preview_surface = tint(c.preview_surface, 0.08);
    c.project_cover = tint(c.project_cover, 0.08);
    c.sidebar = tint(c.sidebar, 0.20);
    c.chrome_start = tint(c.chrome_start, 0.20);
    c.chrome_end = tint(c.chrome_end, 0.20);
    c.secondary = tint(c.secondary, 0.10);
    c.secondary_hover = tint(c.secondary_hover, 0.10);
    c.secondary_active = c.secondary_hover;
    c.toolbar = c.secondary;
    c.tag = c.secondary;
    c.menu_search_bg = c.secondary;
    c.menu_picker_well = c.secondary;
    c.icon_button_hover = (c.secondary_hover << 8) | 0xff;
    c.icon_button_active = c.icon_button_hover;
    c.progress_track = c.secondary_hover;
    c.glass = (tint(c.glass >> 8, 0.10) << 8) | (c.glass & 0xff);
    c.menu_bg = tint(c.menu_bg, 0.15);
    c.surface = c.menu_bg;
    c.floating_toolbar = c.menu_bg;
    c.menu_hover = (tint(c.menu_hover >> 8, 0.15) << 8) | 0xff;
    match mode {
        Palette::Dark => c.menu_selected_hover = c.menu_hover >> 8,
        Palette::Light => c.menu_selected_bg = c.menu_bg,
    }
    rows.odd = c.workspace;
    rows.even = tint(rows.even, 0.05);
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/palette/accent.rs"]
mod tests;
