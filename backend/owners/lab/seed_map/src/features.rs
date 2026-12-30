// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Map features as engine bit flags, and the set of layers a map draws.

// Keep the worker mask, reverse lookup and toolbar order in one table.
// Data pack entries share one layer, with a profile-local index on each point.
macro_rules! layers {
    ($($name:ident = $bit:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Feature {
            $($name,)+
            DataPack(u16),
        }

        impl Feature {
            pub const ALL: [Self; 27] = [$(Self::$name,)+];

            // no-trace: compile-time mapping from a feature to its worker bit.
            pub const fn mask(self) -> u32 {
                match self {
                    $(Self::$name => 1 << $bit,)+
                    Self::DataPack(_) => 1 << 27,
                }
            }
        }
    };
}

layers! {
    Village = 0,
    Outpost = 1,
    Shipwreck = 2,
    Monument = 3,
    Mansion = 4,
    AncientCity = 5,
    TrailRuins = 6,
    TrialChambers = 7,
    RuinedPortal = 8,
    Stronghold = 9,
    SlimeChunk = 10,
    DesertPyramid = 11,
    JungleTemple = 12,
    SwampHut = 13,
    Igloo = 14,
    OceanRuin = 15,
    BuriedTreasure = 16,
    Mineshaft = 17,
    DesertWell = 18,
    Geode = 19,
    Fortress = 20,
    Bastion = 21,
    EndCity = 22,
    EndGateway = 23,
    AbandonedCamp = 24,
    NetherFossil = 25,
    Spawn = 26,
}

impl Feature {
    pub(super) fn decode(value: u32) -> Option<Self> {
        let custom = Self::DataPack(0).mask();
        if (custom..custom + 1024).contains(&value) {
            return Some(Self::DataPack((value - custom) as u16));
        }
        Self::ALL.into_iter().find(|kind| kind.mask() == value)
    }

    /// Families assembled from multiple oriented templates with per-piece bounds.
    pub fn has_jigsaw_layout(self) -> bool {
        matches!(
            self,
            Self::Village
                | Self::AncientCity
                | Self::TrialChambers
                | Self::Bastion
                | Self::Outpost
                | Self::Mansion
                | Self::TrailRuins
        )
    }

    /// The coarsest map scale, in blocks per pixel, at which the marker stays readable.
    pub fn max_scale(self) -> i32 {
        match self {
            Self::SlimeChunk
            | Self::TrialChambers
            | Self::RuinedPortal
            | Self::OceanRuin
            | Self::Mineshaft
            | Self::Geode
            | Self::EndGateway
            | Self::NetherFossil => 4,
            Self::Outpost | Self::Mansion | Self::Stronghold | Self::Fortress | Self::Spawn => 64,
            _ => 16,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layers(pub(super) u32);

impl Layers {
    // no-trace: reads a bit in the local layer mask.
    pub fn contains(self, feature: Feature) -> bool {
        self.0 & feature.mask() != 0
    }
    // no-trace: flips a local bit without sending a marker request.
    pub fn toggle(&mut self, feature: Feature) {
        self.0 ^= feature.mask();
    }
    // no-trace: edits the caller's mask while assembling a single query.
    pub fn set(&mut self, feature: Feature, on: bool) {
        if on {
            self.0 |= feature.mask();
        } else {
            self.0 &= !(feature.mask());
        }
    }
    pub fn count(self) -> u32 {
        self.0.count_ones()
    }
    /// Keeps the selected features whose markers remain readable at scale.
    // no-trace: a scale filter computed inside the tile or marker query.
    pub fn at_scale(self, scale: i32) -> Self {
        let visible = Feature::ALL
            .into_iter()
            .chain([Feature::DataPack(0)])
            .filter(|feature| self.contains(*feature) && scale <= feature.max_scale())
            .fold(0, |mask, feature| mask | feature.mask());
        Self(visible)
    }
}
