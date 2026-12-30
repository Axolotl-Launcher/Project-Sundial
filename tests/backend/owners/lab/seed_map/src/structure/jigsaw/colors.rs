// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Preview swatches. Blocks tinted by the biome or lit in game need explicit colors.

use super::sources::Result;
use serde::Deserialize;
use std::{collections::HashMap, fs::File, path::Path};
use xz2::read::XzDecoder;

#[derive(Deserialize)]
pub(super) struct Colors {
    #[serde(rename = "textureColors")]
    samples: HashMap<String, [f32; 3]>,
}

impl Colors {
    pub(super) fn load(path: &Path) -> Result<Self> {
        Ok(serde_json::from_reader(XzDecoder::new(File::open(path)?))?)
    }

    pub(super) fn rgb(&self, name: &str) -> [u8; 3] {
        let name = name.trim_start_matches("waxed_");
        match name {
            "copper_bulb" | "lantern" | "torch" | "wall_torch" | "glowstone" => [255, 200, 106],
            "soul_lantern" | "soul_fire" => [96, 237, 247],
            "vault" => [216, 127, 72],
            "trial_spawner" | "spawner" => [56, 47, 69],
            "chest" | "barrel" => [255, 181, 37],
            "trapped_chest" => [232, 112, 46],
            "diamond_block" => [82, 223, 211],
            "lapis_block" => [33, 75, 157],
            "tnt" => [193, 67, 44],
            "cobweb" | "web" => [202, 207, 210],
            "bookshelf" => [154, 106, 63],
            "decorated_pot" => [161, 88, 65],
            "water" => [50, 113, 188],
            "lava" | "fire" => [255, 115, 23],
            "grass_block" | "grass" | "short_grass" | "tall_grass" => [122, 166, 87],
            "grass_path" | "dirt_path" => [152, 122, 77],
            "wheat" => [213, 185, 71],
            "snow" | "snow_block" | "powder_snow" => [241, 251, 255],
            "tuff_bricks" => [95, 110, 103],
            "polished_tuff" | "polished_tuff_slab" => [119, 131, 123],
            _ if name.ends_with("_leaves") => [76, 130, 67],
            _ if name.starts_with("oxidized_") => [72, 170, 145],
            _ => self.sample(name),
        }
    }

    fn sample(&self, name: &str) -> [u8; 3] {
        let base = [
            "_stairs", "_slab", "_wall", "_fence", "_door", "_bed", "_carpet",
        ]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name);
        let candidates = [
            name.to_owned(),
            format!("{name}_side"),
            format!("{name}_top"),
            base.to_owned(),
            format!("{base}s"),
            format!("{base}_planks"),
            format!("{base}_wool"),
        ];
        candidates
            .iter()
            .find_map(|key| self.samples.get(&format!("minecraft:block/{key}")))
            .map_or([135, 141, 154], |rgb| {
                rgb.map(|c| (c.powf(1. / 2.2) * 255.) as u8)
            })
    }
}
