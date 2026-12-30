// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Banner designs and the layer operations the editor builds on.

use crate::colors::DyeColor;
use crate::patterns::{BannerPattern, MAX_BANNER_LAYERS};
use serde::{Deserialize, Serialize};

/// One pattern layer, painted over the layers before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BannerLayer {
    pub pattern: BannerPattern,
    pub color: DyeColor,
}

/// A banner design. Layers are in application order: later layers paint over earlier ones.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BannerDesign {
    pub base_color: DyeColor,
    pub layers: Vec<BannerLayer>,
}

impl BannerDesign {
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn new(base_color: DyeColor) -> Self {
        Self {
            base_color,
            layers: Vec::new(),
        }
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn at_layer_limit(&self) -> bool {
        self.layers.len() >= MAX_BANNER_LAYERS
    }

    /// Drops layers past the survival limit.
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn clamp_layers(&mut self) {
        self.layers.truncate(MAX_BANNER_LAYERS);
    }

    /// The design as it will look once `replacement` stands in for the layer at
    /// `index`. The slot is kept so a layer under other layers previews under
    /// them too. A missing index appends, which is where a new layer lands.
    // no-trace: pure banner domain computation; no I/O or span context.
    pub fn with_layer_replaced(&self, index: Option<usize>, replacement: BannerLayer) -> Self {
        let mut layers = self.layers.clone();
        match index {
            Some(index) if index < layers.len() => layers[index] = replacement,
            _ => layers.push(replacement),
        }
        Self {
            base_color: self.base_color,
            layers,
        }
    }
}
