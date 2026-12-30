// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

// Text, surface and elevation colors for the launcher palettes.

use crate::{BoxShadow, Hsla, px, rgb, tokens::shadow_offset};

pub(crate) struct Colors {
    pub(crate) foreground: &'static str,
    pub(crate) muted_text: &'static str,
    pub(crate) primary: &'static str,
    pub(crate) on_primary: &'static str,
    pub(crate) primary_hover: &'static str,
    pub(crate) primary_active: &'static str,
    pub(crate) secondary: &'static str,
    pub(crate) secondary_hover: &'static str,
    pub(crate) secondary_active: &'static str,
    pub(crate) border: &'static str,
    /// The hairline around Kit's default buttons and plain fields.
    pub(crate) control_border: &'static str,
    pub(crate) focus: &'static str,
    pub(crate) workspace: u32,
    pub(crate) panel_edge: u32,
    /// Continuous shell surface shared by the navigation rail and title bar.
    pub(crate) sidebar: u32,
    pub(crate) plate: u32,
    pub(crate) pane: u32,
    pub(crate) card: u32,
    pub(crate) preview_surface: u32,
    pub(crate) modrinth: u32,
    pub(crate) curseforge: u32,
    pub(crate) project_cover: u32,
    pub(crate) project_selected: u32,
    pub(crate) floating_toolbar: u32,
    pub(crate) toolbar: u32,
    pub(crate) icon_button_foreground: u32,
    pub(crate) accent_soft: u32,
    /// Hover fill of an accent-selected control; distinct from the unselected hover wash.
    pub(crate) accent_soft_hover: u32,
    /// Pressed fill of an accent-selected control.
    pub(crate) accent_soft_active: u32,
    pub(crate) accent_text: u32,
    pub(crate) nav_selected: u32,
    pub(crate) glass: u32,
    pub(crate) tag: u32,
    pub(crate) amber: u32,
    pub(crate) amber_fill: u32,
    pub(crate) teal: u32,
    pub(crate) teal_fill: u32,
    pub(crate) danger_text: u32,
    pub(crate) icon_button_hover: u32,
    /// Pressed wash of a quiet icon action, kept separate from its hover wash.
    pub(crate) icon_button_active: u32,
    pub(crate) switch_track: &'static str,
    pub(crate) switch_off_thumb: u32,
    pub(crate) surface: u32,
    pub(crate) menu_bg: u32,
    pub(crate) menu_selected_bg: u32,
    /// Hover fill of a highlighted menu choice, distinct from `menu_hover`.
    pub(crate) menu_selected_hover: u32,
    pub(crate) menu_hover: u32,
    pub(crate) menu_separator: u32,
    pub(crate) menu_section: u32,
    pub(crate) menu_search_bg: u32,
    pub(crate) menu_picker_well: u32,
    pub(crate) menu_shadow_far: u32,
    pub(crate) menu_shadow_near: u32,
    pub(crate) progress_track: u32,
    /// The filled share of a control whose background reports progress.
    pub(crate) progress_fill: u32,
    pub(crate) on_teal: u32,
    chrome: &'static str,
    field: u32,
    glass_shadow: u32,
}

/// Low-glare navy surfaces. `card` is #202330, a further desaturated and
/// darkened step from #24293B; lighter elevation steps and muted blue-gray
/// selection fills stay in the same low-chroma family. Brand pinks remain
/// reserved for primary actions and accent text.
pub(super) const DARK: Colors = Colors {
    foreground: "#F1F3F8",
    muted_text: "#A4ACBE",
    primary: "#FF76A7",
    on_primary: "#2C0A1B",
    primary_hover: "#FF91B9",
    primary_active: "#F76098",
    secondary: "#282E40",
    secondary_hover: "#2F364B",
    secondary_active: "#374057",
    border: "#31384B",
    control_border: "#353E52",
    focus: "#FF8AB4",
    workspace: 0x12141D,
    panel_edge: 0x2A3041,
    sidebar: 0x181E2F,
    plate: 0x181C28,
    pane: 0x1D202D,
    card: 0x202330,
    preview_surface: 0x1D202D,
    modrinth: 0x52DC97,
    curseforge: 0xFF975F,
    project_cover: 0x171B26,
    project_selected: 0x293046,
    floating_toolbar: 0x262C3F,
    toolbar: 0x293044,
    icon_button_foreground: 0xC3CADB,
    accent_soft: 0x272E42,
    accent_soft_hover: 0x333A50,
    accent_soft_active: 0x383F56,
    accent_text: 0xFF8AB4,
    nav_selected: 0x2B3246,
    glass: 0x202330FA,
    tag: 0x272D3E,
    amber: 0xDDB055,
    amber_fill: 0xDDB05524,
    teal: 0x72DBAF,
    teal_fill: 0x72DBAF1F,
    danger_text: 0xFF9FA6,
    icon_button_hover: 0xD9DEE912,
    icon_button_active: 0xD9DEE924,
    switch_track: "#353E50",
    switch_off_thumb: 0xA4ACBE,
    surface: 0x202330,
    menu_bg: 0x242A3A,
    menu_selected_bg: 0x2A3046,
    menu_selected_hover: 0x333A50,
    menu_hover: 0xD9DEE912,
    menu_separator: 0xCBD3E61C,
    menu_section: 0xA4ACBE,
    menu_search_bg: 0x161A24,
    menu_picker_well: 0x171B26,
    menu_shadow_far: 0x00000055,
    menu_shadow_near: 0x00000033,
    progress_track: 0x353E52,
    progress_fill: 0x3D485F,
    on_teal: 0x11251D,
    chrome: "#151923",
    field: 0x161A24,
    glass_shadow: 0x00000040,
};

pub(super) const LIGHT: Colors = Colors {
    foreground: "#17181E",
    muted_text: "#5C5E68",
    primary: "#C6215D",
    on_primary: "#FFFFFF",
    primary_hover: "#B71E58",
    primary_active: "#9F174A",
    secondary: "#FFFFFF",
    secondary_hover: "#EFF0F4",
    secondary_active: "#E5E6EC",
    border: "#D9DAE0",
    control_border: "#D6D7DE",
    focus: "#B71E58",
    workspace: 0xF1F2F5,
    panel_edge: 0xE3E4E9,
    sidebar: 0xFFFFFF,
    plate: 0xFCFCFE,
    pane: 0xFFFFFF,
    card: 0xFFFFFF,
    preview_surface: 0xFFFFFF,
    modrinth: 0x087745,
    curseforge: 0xBC501A,
    project_cover: 0xE7E8ED,
    project_selected: 0xFFF6F9,
    floating_toolbar: 0xFFFFFF,
    toolbar: 0xFFFFFF,
    icon_button_foreground: 0x474955,
    accent_soft: 0xFCEBF2,
    accent_soft_hover: 0xFADAE8,
    accent_soft_active: 0xF9D0E2,
    accent_text: 0xB71E58,
    nav_selected: 0xFEE6EF,
    glass: 0xFFFFFFFA,
    tag: 0xF0F1F4,
    amber: 0x75500F,
    amber_fill: 0xA874141F,
    teal: 0x097953,
    teal_fill: 0x09795312,
    danger_text: 0xA73342,
    icon_button_hover: 0x19192910,
    icon_button_active: 0x1919291E,
    switch_track: "#D6D7DE",
    switch_off_thumb: 0x5C5E68,
    surface: 0xFFFFFF,
    menu_bg: 0xFFFFFF,
    menu_selected_bg: 0xFCEBF2,
    menu_selected_hover: 0xFADAE8,
    menu_hover: 0x19192910,
    menu_separator: 0x1919291B,
    menu_section: 0x5C5E68,
    menu_search_bg: 0xF8F9FB,
    menu_picker_well: 0xE7E8ED,
    menu_shadow_far: 0x17181E26,
    menu_shadow_near: 0x17181E12,
    progress_track: 0xE3E4E9,
    progress_fill: 0xF8CBDD,
    on_teal: 0xFFFFFF,
    chrome: "#FFFFFF",
    field: 0xF8F9FB,
    glass_shadow: 0x1A102322,
};

impl Colors {
    pub(crate) fn chrome(&self) -> &'static str {
        self.chrome
    }

    pub(crate) fn recessed(&self) -> Hsla {
        rgb(self.field).into()
    }

    pub(crate) fn glass_elevation(&self) -> Vec<BoxShadow> {
        vec![shadow_offset(self.glass_shadow, px(3.), px(10.), false)]
    }

    pub(crate) fn menu_elevation(&self) -> Vec<BoxShadow> {
        vec![
            // CSS/Figma blur radii are 2x GPUI's Gaussian sigma.
            shadow_offset(self.menu_shadow_far, px(12.), px(16.), false),
            shadow_offset(self.menu_shadow_near, px(2.), px(3.), false),
        ]
    }
}
