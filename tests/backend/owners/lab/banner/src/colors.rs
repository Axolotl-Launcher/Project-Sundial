// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn dye_colors_follow_the_game_index_and_accept_namespaced_names() {
    assert_eq!(DyeColor::ALL.len(), 16);
    assert_eq!(DyeColor::White.nbt_index(), 0);
    assert_eq!(DyeColor::Black.nbt_index(), 15);
    assert_eq!(DyeColor::LightBlue.id(), "light_blue");
    assert_eq!(DyeColor::normalize(" Minecraft:RED "), Some(DyeColor::Red));
    assert_eq!(DyeColor::from_nbt_index(14), Some(DyeColor::Red));
    assert_eq!(DyeColor::from_nbt_index(16), None);
    assert_eq!(DyeColor::Red.hex(), "#b02e26");
    assert_eq!(DyeColor::Red.rgb(), [0xb0, 0x2e, 0x26]);
    assert_eq!(DyeColor::Red.banner_item(), "minecraft:red_banner");
    assert_eq!(DyeColor::Red.dye_item(), "minecraft:red_dye");
}
