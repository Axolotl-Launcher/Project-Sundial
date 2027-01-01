// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::seed_map::Dimension;
use image::{Rgba, RgbaImage};

const DARKEN: u16 = 77;
const LIGHTEN: u16 = 51;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Tint {
    biomes: [u64; 4],
    lighten: bool,
}

impl Tint {
    pub fn new(biomes: impl IntoIterator<Item = u8>, dimension: Dimension) -> Option<Self> {
        let mut tint = Self {
            biomes: [0; 4],
            lighten: dimension != Dimension::Overworld,
        };
        for id in biomes {
            tint.insert(id);
        }
        (tint.biomes != [0; 4]).then_some(tint)
    }

    fn insert(&mut self, id: u8) {
        if let Some(word) = self.biomes.get_mut(usize::from(id / 64)) {
            *word |= 1 << (id % 64);
        }
    }

    pub fn contains(self, id: u8) -> bool {
        self.biomes
            .get(usize::from(id / 64))
            .is_some_and(|word| word & (1 << (id % 64)) != 0)
    }

    fn fade(self, channel: u8) -> u8 {
        let value = u16::from(channel);
        let faded = if self.lighten {
            255 - (((255 - value) * LIGHTEN) >> 8)
        } else {
            (value * DARKEN) >> 8
        };
        u8::try_from(faded).unwrap_or(u8::MAX)
    }

    pub fn apply(self, base: &RgbaImage, ids: &[u8]) -> RgbaImage {
        let mut image = base.clone();
        let faded = image
            .pixels_mut()
            .zip(ids)
            .filter(|(_, id)| !self.contains(**id));
        for (pixel, _) in faded {
            let Rgba([r, g, b, a]) = *pixel;
            *pixel = Rgba([self.fade(r), self.fade(g), self.fade(b), a]);
        }
        image
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/canvas/highlight.rs"]
mod tests;
