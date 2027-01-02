// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DataDir, Dimension, InvalidSlice, Renderer, World};
use serde::Deserialize;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct VersionProfile {
    pub features: [u32; 3],
    pub underground: [u8; 3],
    pub biomes: Vec<u8>,
    pub ores: Vec<u8>,
}

impl VersionProfile {
    pub fn dimension_index(dimension: Dimension) -> usize {
        match dimension {
            Dimension::Overworld => 0,
            Dimension::Nether => 1,
            Dimension::End => 2,
        }
    }
}

impl Renderer {
    pub async fn profile(
        &self,
        root: &DataDir,
        version: &str,
    ) -> Result<VersionProfile, InvalidSlice> {
        let world = World::new("0", version, Dimension::Overworld, 64)?;
        let reply = self
            .0
            .call(root, world.command("profile"))
            .await
            .map_err(InvalidSlice::Engine)?;
        serde_json::from_value(reply).map_err(|error| InvalidSlice::Engine(error.to_string()))
    }
}
