// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Each equipped piece owns its material, pattern and inlay.
use super::texture::bundled;
use image::{RgbaImage, imageops};

pub(super) const SLOTS: [&str; 4] = ["helmet", "chestplate", "leggings", "boots"];
pub(super) const METALS: [&str; 8] = [
    "leather",
    "chainmail",
    "copper",
    "gold",
    "iron",
    "diamond",
    "netherite",
    "turtle",
];
pub(super) const PATTERNS: [&str; 18] = [
    "bolt",
    "coast",
    "dune",
    "eye",
    "flow",
    "host",
    "raiser",
    "rib",
    "sentry",
    "shaper",
    "silence",
    "snout",
    "spire",
    "tide",
    "vex",
    "ward",
    "wayfinder",
    "wild",
];
pub(super) const INLAYS: [&str; 11] = [
    "amethyst",
    "copper",
    "diamond",
    "emerald",
    "gold",
    "iron",
    "lapis",
    "netherite",
    "quartz",
    "redstone",
    "resin",
];

pub(super) fn label(name: &str) -> &'static str {
    match name {
        "helmet" => "armor.helmet",
        "chestplate" => "armor.chestplate",
        "leggings" => "armor.leggings",
        "boots" => "armor.boots",
        "leather" => "armor.leather",
        "chainmail" => "armor.chainmail",
        "copper" => "armor.copper",
        "gold" => "armor.gold",
        "iron" => "armor.iron",
        "diamond" => "armor.diamond",
        "netherite" => "armor.netherite",
        "turtle" => "armor.turtle",
        "bolt" => "armor.bolt",
        "coast" => "armor.coast",
        "dune" => "armor.dune",
        "eye" => "armor.eye",
        "flow" => "armor.flow",
        "host" => "armor.host",
        "raiser" => "armor.raiser",
        "rib" => "armor.rib",
        "sentry" => "armor.sentry",
        "shaper" => "armor.shaper",
        "silence" => "armor.silence",
        "snout" => "armor.snout",
        "spire" => "armor.spire",
        "tide" => "armor.tide",
        "vex" => "armor.vex",
        "ward" => "armor.ward",
        "wayfinder" => "armor.wayfinder",
        "wild" => "armor.wild",
        "amethyst" => "armor.amethyst",
        "emerald" => "armor.emerald",
        "lapis" => "armor.lapis",
        "quartz" => "armor.quartz",
        "redstone" => "armor.redstone",
        "resin" => "armor.resin",
        _ => "armor.none",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Piece {
    pub material: Option<&'static str>,
    pub pattern: Option<&'static str>,
    pub inlay: &'static str,
}

impl Default for Piece {
    fn default() -> Self {
        Self {
            material: None,
            pattern: None,
            inlay: "iron",
        }
    }
}

pub(super) fn item(slot: &str, material: Option<&str>) -> String {
    let Some(material) = material else {
        return format!("slot/{slot}.png");
    };
    let item = match material {
        "leather" => "leather_default",
        "gold" => "golden",
        other => other,
    };
    format!("item/{item}_{slot}.png")
}

pub(super) fn ingredient(inlay: &str) -> String {
    let item = match inlay {
        "amethyst" => "amethyst_shard".to_owned(),
        "lapis" => "lapis_lazuli".to_owned(),
        "resin" => "resin_brick".to_owned(),
        "gold" | "copper" | "iron" | "netherite" => format!("{inlay}_ingot"),
        other => other.to_owned(),
    };
    format!("item/{item}.png")
}

impl Piece {
    pub fn texture(self, leggings: bool) -> Option<RgbaImage> {
        let layer = if leggings { "leggings" } else { "humanoid" };
        let material = self.material?;
        let name = if material == "turtle" {
            "turtle_scute"
        } else {
            material
        };
        let mut base = bundled(&format!("entity/{layer}/{name}.png"))?;
        if material == "leather" {
            dye_leather(&mut base);
            let overlay = bundled(&format!("entity/{layer}/leather_overlay.png"))?;
            imageops::overlay(&mut base, &overlay, 0, 0);
        }
        if let Some(pattern) = self.pattern {
            let trim = recolor(layer, pattern, self.inlay, self.inlay == material)?;
            imageops::overlay(&mut base, &trim, 0, 0);
        }
        Some(base)
    }
}

fn dye_leather(base: &mut RgbaImage) {
    for pixel in base.pixels_mut() {
        for (component, tint) in pixel.0.iter_mut().zip([160u16, 101, 64]) {
            *component = (u16::from(*component) * tint / 255) as u8;
        }
    }
}

fn recolor(layer: &str, pattern: &str, inlay: &str, darker: bool) -> Option<RgbaImage> {
    let mut trim = bundled(&format!("trim/{layer}/{pattern}.png"))?;
    let source = bundled("trim/palettes/trim_palette.png")?;
    let suffix = if darker { "_darker" } else { "" };
    let target = bundled(&format!("trim/palettes/{inlay}{suffix}.png"))?;
    for pixel in trim.pixels_mut().filter(|pixel| pixel[3] != 0) {
        let (_, color) = source
            .pixels()
            .zip(target.pixels())
            .min_by_key(|(sample, _)| {
                (0..3)
                    .map(|i| (i32::from(sample[i]) - i32::from(pixel[i])).pow(2))
                    .sum::<i32>()
            })?;
        pixel.0[..3].copy_from_slice(&color.0[..3]);
    }
    Some(trim)
}
