// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Vanilla Java Edition dye colors in the game's dye color index order.

use axlauncher_attributes::compat;
use serde::{Deserialize, Serialize};

/// A vanilla dye color, ordered like the game's dye color index (0 white … 15 black).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DyeColor {
    White,
    Orange,
    Magenta,
    LightBlue,
    Yellow,
    Lime,
    Pink,
    Gray,
    LightGray,
    Cyan,
    Purple,
    Blue,
    Brown,
    Green,
    Red,
    Black,
}

struct DyeDefinition {
    color: DyeColor,
    id: &'static str,
    /// The hex color the game multiplies banner textures by.
    hex: &'static str,
}

const DEFINITIONS: [DyeDefinition; 16] = [
    DyeDefinition {
        color: DyeColor::White,
        id: "white",
        hex: "#f9fffe",
    },
    DyeDefinition {
        color: DyeColor::Orange,
        id: "orange",
        hex: "#f9801d",
    },
    DyeDefinition {
        color: DyeColor::Magenta,
        id: "magenta",
        hex: "#c74ebd",
    },
    DyeDefinition {
        color: DyeColor::LightBlue,
        id: "light_blue",
        hex: "#3ab3da",
    },
    DyeDefinition {
        color: DyeColor::Yellow,
        id: "yellow",
        hex: "#fed83d",
    },
    DyeDefinition {
        color: DyeColor::Lime,
        id: "lime",
        hex: "#80c71f",
    },
    DyeDefinition {
        color: DyeColor::Pink,
        id: "pink",
        hex: "#f38baa",
    },
    DyeDefinition {
        color: DyeColor::Gray,
        id: "gray",
        hex: "#474f52",
    },
    DyeDefinition {
        color: DyeColor::LightGray,
        id: "light_gray",
        hex: "#9d9d97",
    },
    DyeDefinition {
        color: DyeColor::Cyan,
        id: "cyan",
        hex: "#169c9c",
    },
    DyeDefinition {
        color: DyeColor::Purple,
        id: "purple",
        hex: "#8932b8",
    },
    DyeDefinition {
        color: DyeColor::Blue,
        id: "blue",
        hex: "#3c44aa",
    },
    DyeDefinition {
        color: DyeColor::Brown,
        id: "brown",
        hex: "#835432",
    },
    DyeDefinition {
        color: DyeColor::Green,
        id: "green",
        hex: "#5e7c16",
    },
    DyeDefinition {
        color: DyeColor::Red,
        id: "red",
        hex: "#b02e26",
    },
    DyeDefinition {
        color: DyeColor::Black,
        id: "black",
        hex: "#1d1d21",
    },
];

impl DyeColor {
    pub const ALL: [Self; 16] = [
        Self::White,
        Self::Orange,
        Self::Magenta,
        Self::LightBlue,
        Self::Yellow,
        Self::Lime,
        Self::Pink,
        Self::Gray,
        Self::LightGray,
        Self::Cyan,
        Self::Purple,
        Self::Blue,
        Self::Brown,
        Self::Green,
        Self::Red,
        Self::Black,
    ];

    fn definition(self) -> &'static DyeDefinition {
        &DEFINITIONS[self as usize]
    }

    /// Registry id without the `minecraft:` namespace.
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn id(self) -> &'static str {
        self.definition().id
    }

    /// Index stored in the pre-1.20.5 `Base` and `Color` NBT fields.
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn nbt_index(self) -> u8 {
        self as u8
    }

    /// Dye damage stored by 1.12 and earlier, where black is 0 and white is 15.
    #[compat(
        reason = "Java 1.12 and earlier reversed the dye damage order for banner items",
        remove_when = "Classic 1.12 banner import and export are dropped"
    )]
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn dye_damage(self) -> u8 {
        15 - self as u8
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    /// Diffuse hex color used to tint banner textures.
    pub fn hex(self) -> &'static str {
        self.definition().hex
    }

    pub fn rgb(self) -> [u8; 3] {
        hex_to_rgb(self.hex())
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn banner_item(self) -> String {
        format!("minecraft:{}_banner", self.id())
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn dye_item(self) -> String {
        format!("minecraft:{}_dye", self.id())
    }

    /// Accepts `red`, `minecraft:red` and mixed case.
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn normalize(value: &str) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase();
        let normalized = normalized.strip_prefix("minecraft:").unwrap_or(&normalized);
        Self::from_id(normalized)
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn from_id(id: &str) -> Option<Self> {
        DEFINITIONS
            .iter()
            .find(|definition| definition.id == id)
            .map(|definition| definition.color)
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn from_nbt_index(index: i64) -> Option<Self> {
        usize::try_from(index)
            .ok()
            .and_then(|index| DEFINITIONS.get(index))
            .map(|definition| definition.color)
    }

    /// Reads the 1.12 and earlier dye damage order, where black is 0 and white is 15.
    #[compat(
        reason = "Java 1.12 and earlier reversed the dye damage order for banner items",
        remove_when = "Classic 1.12 banner import and export are dropped"
    )]
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn from_dye_damage(damage: i64) -> Option<Self> {
        Self::from_nbt_index(15 - damage)
    }
}

pub fn hex_to_rgb(hex: &str) -> [u8; 3] {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or_default();
    [
        ((value >> 16) & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    ]
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/lab/banner/src/colors.rs"]
mod tests;
