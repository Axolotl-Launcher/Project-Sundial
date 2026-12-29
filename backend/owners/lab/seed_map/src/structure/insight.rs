// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! What the details panel shows besides geometry: variant, pieces, containers and limits.

use super::native::{
    Capabilities, Container, Landmark, MansionPart, Native, Piece, Position, Variant,
};
use serde::Deserialize;
use std::collections::BTreeMap;

/// The limit reported when any container uses an estimated loot seed.
const LOOT_SEED_ESTIMATED: &str = "loot_seed_estimated";

/// Structure facts shared by the inspector and area searches.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "Native")]
pub struct Insight {
    pub supported: bool,
    pub truncated: bool,
    variant: Option<Variant>,
    pub capabilities: Capabilities,
    pieces: Vec<PieceInfo>,
    containers: Vec<Container>,
    /// Gameplay-dependent vaults, spawners and empty containers have no seeded inventory.
    markers: Vec<Landmark>,
    /// Counts of village buildings by profession, independent of occupied jobs.
    professions: BTreeMap<String, u32>,
    pub limits: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PieceInfo {
    pub id: usize,
    pub name: String,
    pub rotation: i32,
    pub mirror: u8,
    pub role: Option<MansionPart>,
    pub floor: Option<u8>,
    /// `None` when the engine knows the piece but not where it sits.
    pub position: Option<Position>,
    pub eyes: Option<u8>,
    /// Whether the engine reported a footprint the 2D map can project.
    pub bounded: bool,
}

impl From<&Piece> for PieceInfo {
    fn from(piece: &Piece) -> Self {
        Self {
            id: piece.id,
            name: piece.name.clone(),
            rotation: piece.rotation,
            mirror: piece.mirror,
            role: piece.role,
            floor: piece.floor,
            position: (piece.position_known != Some(false)).then(|| piece.position.xyz()),
            eyes: piece.portal_eyes,
            bounded: piece.position_known != Some(false)
                && piece.min.is_some()
                && piece.max.is_some(),
        }
    }
}

impl From<Native> for Insight {
    fn from(native: Native) -> Self {
        let mut limits = native.limits;
        if native
            .containers
            .iter()
            .any(|container| container.estimated)
        {
            limits.extend([LOOT_SEED_ESTIMATED.to_owned()]);
        }
        Self {
            supported: native.supported,
            truncated: native.truncated,
            variant: native.variant,
            capabilities: native.capabilities.unwrap_or(Capabilities {
                variant: native.variant.is_some(),
                containers: !native.containers.is_empty(),
            }),
            pieces: native
                .pieces
                .iter()
                .filter(|p| !super::guide(&p.name))
                .map(PieceInfo::from)
                .collect(),
            containers: native.containers,
            markers: native.markers,
            professions: native.professions,
            limits,
        }
    }
}
impl Insight {
    pub fn markers(&self) -> impl ExactSizeIterator<Item = &Landmark> {
        self.markers.iter()
    }

    pub fn professions(&self) -> impl ExactSizeIterator<Item = (&str, u32)> {
        self.professions
            .iter()
            .map(|(job, &count)| (job.as_str(), count))
    }

    pub fn containers(&self) -> impl ExactSizeIterator<Item = &Container> {
        self.containers.iter()
    }

    pub fn pieces(&self) -> impl ExactSizeIterator<Item = &PieceInfo> {
        self.pieces.iter()
    }

    pub fn variant(&self) -> Option<Variant> {
        self.variant
    }

    pub fn has_limit(&self, limit: &str) -> bool {
        self.limits.iter().any(|value| value == limit)
    }
}
