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
    pub(crate) workspace: &'static str,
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
    pub(crate) switch_track: &'static str,
    pub(crate) switch_off_thumb: u32,
    pub(crate) surface: u32,
    pub(crate) menu_bg: u32,
    pub(crate) menu_selected_bg: u32,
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
    field: &'static str,
    recessed: u32,
    glass_shadow: u32,
}

pub(super) const DARK: Colors = Colors {
    foreground: "#EFF2FF",
    muted_text: "#A6AFC8",
    primary: "#F56DA6",
    on_primary: "#241320",
    primary_hover: "#FF87B8",
    primary_active: "#E65B92",
    secondary: "#3B4159",
    secondary_hover: "#434960",
    secondary_active: "#343A50",
    border: "#FFFFFF17",
    control_border: "#FFFFFF1C",
    focus: "#FF84B4",
    workspace: "#1F2231",
    card: 0x2E3347,
    preview_surface: 0x2C3144,
    modrinth: 0x68E5A5,
    curseforge: 0xFF975F,
    project_cover: 0x252939,
    project_selected: 0x44374C,
    floating_toolbar: 0x383F58,
    toolbar: 0x343A50,
    icon_button_foreground: 0xC3C9DF,
    accent_soft: 0x4B3D56,
    accent_text: 0xFF98C2,
    nav_selected: 0x59364F,
    glass: 0x33394FF2,
    tag: 0x383E54,
    amber: 0xDDB055,
    amber_fill: 0xDDB05524,
    teal: 0x61DBB5,
    teal_fill: 0x61DBB51C,
    danger_text: 0xFF9FA6,
    icon_button_hover: 0xAACCFF12,
    switch_track: "#42495F",
    switch_off_thumb: 0xA6AFC8,
    surface: 0x2B3043,
    menu_bg: 0x33394F,
    menu_selected_bg: 0x4B3D56,
    menu_hover: 0xAACCFF12,
    menu_separator: 0xFFFFFF17,
    menu_section: 0xA6AFC8,
    menu_search_bg: 0x202435,
    menu_picker_well: 0x252939,
    menu_shadow_far: 0x080B1852,
    menu_shadow_near: 0x080B1838,
    progress_track: 0x414860,
    progress_fill: 0x70395C,
    on_teal: 0x12241F,
    chrome: "#191A24",
    field: "#181B28",
    recessed: 0x181B28,
    glass_shadow: 0x080B1842,
};

pub(super) const LIGHT: Colors = Colors {
    foreground: "#242C40",
    muted_text: "#546078",
    primary: "#D6538C",
    // White lettering in the mockup falls below 4.5:1 on this pink.
    on_primary: "#1B1018",
    primary_hover: "#E4639B",
    primary_active: "#D45088",
    secondary: "#E1E7F0",
    secondary_hover: "#D8E0ED",
    secondary_active: "#CDD7E7",
    border: "#35446024",
    control_border: "#35446038",
    focus: "#A12F65",
    workspace: "#EDF1F7",
    card: 0xF4F6FA,
    preview_surface: 0xF6F8FC,
    modrinth: 0x128051,
    curseforge: 0xBC501A,
    project_cover: 0xDCE4F0,
    project_selected: 0xF3DFEA,
    floating_toolbar: 0xF3F6FC,
    toolbar: 0xE1E7F0,
    icon_button_foreground: 0x4B5872,
    accent_soft: 0xF2DDE9,
    accent_text: 0x8E2B57,
    nav_selected: 0xEED6E5,
    glass: 0xF3F6FCF2,
    tag: 0xE2E8F2,
    amber: 0x75500F,
    amber_fill: 0xA874141F,
    teal: 0x146963,
    teal_fill: 0x198E871F,
    danger_text: 0xA73342,
    icon_button_hover: 0x455D8614,
    switch_track: "#CBD5E4",
    switch_off_thumb: 0x5C6880,
    surface: 0xF8FAFD,
    menu_bg: 0xF8FAFD,
    menu_selected_bg: 0xF2DDE9,
    menu_hover: 0x455D8614,
    menu_separator: 0x35446024,
    menu_section: 0x546078,
    menu_search_bg: 0xE6ECF5,
    menu_picker_well: 0xDFE6F1,
    menu_shadow_far: 0x202D4829,
    menu_shadow_near: 0x202D481A,
    progress_track: 0xCDDAEB,
    progress_fill: 0xEDC4DA,
    on_teal: 0xFFFFFF,
    chrome: "#DEE5F0",
    field: "#E1E8F2",
    recessed: 0xE1E8F2,
    glass_shadow: 0x202D4829,
};

impl Colors {
    pub(crate) fn chrome(&self) -> &'static str {
        self.chrome
    }

    pub(crate) fn field(&self) -> &'static str {
        self.field
    }

    pub(crate) fn recessed(&self) -> Hsla {
        rgb(self.recessed).into()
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
