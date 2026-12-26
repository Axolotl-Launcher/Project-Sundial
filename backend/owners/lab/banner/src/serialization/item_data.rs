// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Item NBT and 1.12 damage-value export helpers for non-modern game versions.

use super::{CLASSIC_BANNER_ITEM, join_comma};
use crate::design::BannerDesign;
use crate::patterns::pattern_definition;
use axlauncher_attributes::compat;

#[compat(
    reason = "Java 1.12 and older store the banner color in the item damage value",
    remove_when = "Classic 1.12 banner export is dropped"
)]
pub(super) fn classic_give_command(
    design: &BannerDesign,
    target: &str,
    count: i32,
    data: &str,
) -> String {
    let suffix = if data.is_empty() {
        String::new()
    } else {
        format!(" {data}")
    };
    format!(
        "/give {target} {CLASSIC_BANNER_ITEM} {count} {}{suffix}",
        design.base_color.dye_damage()
    )
}

/// Item NBT from 1.13 to 1.20.4 uses the modern dye index and pattern short codes.
#[compat(
    reason = "Java 1.13 to 1.20.4 store banner patterns in BlockEntityTag NBT",
    remove_when = "Item NBT banner export is dropped"
)]
pub(super) fn nbt_item_data(design: &BannerDesign) -> String {
    let base = design.base_color.nbt_index();
    let patterns = join_comma(design.layers.iter().map(|layer| {
        let color = format!("{}b", layer.color.nbt_index());
        let definition = pattern_definition(layer.pattern);
        // 1.20.5 patterns have no short code; the game ignores them in this dialect.
        let code = definition.short_code.unwrap_or(definition.id);
        format!("{{Pattern:\"{code}\",Color:{color}}}")
    }));
    format!("{{BlockEntityTag:{{Base:{base}b,Patterns:[{patterns}]}}}}")
}

#[compat(
    reason = "Java 1.12 and older reverse dye damage values in banner block entity NBT",
    remove_when = "Classic 1.12 banner export is dropped"
)]
pub(super) fn classic_item_data(design: &BannerDesign) -> String {
    let base = design.base_color.dye_damage();
    let patterns = join_comma(design.layers.iter().map(|layer| {
        let color = format!("{}b", layer.color.dye_damage());
        let definition = pattern_definition(layer.pattern);
        let code = definition.short_code.unwrap_or(definition.id);
        format!("{{Pattern:\"{code}\",Color:{color}}}")
    }));
    format!("{{BlockEntityTag:{{Base:{base}b,Patterns:[{patterns}]}}}}")
}
