// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The engine's structure details reply and the bundled template packs, as deserialized.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub(super) type Position = [i32; 3];

const fn yes() -> bool {
    true
}

#[derive(Deserialize)]
pub(super) struct Monument {
    pub(super) openings: Vec<u8>,
    pub(super) rooms: Vec<Room>,
}

#[derive(Deserialize)]
pub(super) struct Room {
    pub(super) cell: i8,
    pub(super) design: u8,
    pub(super) pillar: u8,
    #[serde(default)]
    pub(super) sponges: [u64; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Enchantment {
    pub id: String,
    pub level: u32,
}

#[derive(Deserialize)]
pub(crate) struct Native {
    #[serde(default = "yes")]
    pub supported: bool,
    pub pieces: Vec<Piece>,
    pub(super) monument: Option<Monument>,
    #[serde(default)]
    pub variant: Option<Variant>,
    #[serde(default)]
    pub containers: Vec<Container>,
    #[serde(default)]
    pub markers: Vec<Landmark>,
    #[serde(default)]
    pub professions: BTreeMap<String, u32>,
    #[serde(default)]
    pub limits: Vec<String>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub capabilities: Option<Capabilities>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Capabilities {
    pub variant: bool,
    pub containers: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Variant {
    pub start: i32,
    pub rotation: i32,
    pub mirror: i32,
    pub biome: i32,
    pub abandoned: bool,
    pub giant: bool,
    pub underground: bool,
    pub air_pocket: bool,
    pub basement: bool,
    pub cracked: bool,
    pub size: i32,
    pub offset: Coord,
}

/// Accepts both `{x, y, z}` objects and `[x, y, z]` arrays, as the engine emits both.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Coord {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Coord {
    pub fn xyz(self) -> Position {
        [self.x, self.y, self.z]
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Piece {
    #[serde(default)]
    pub id: usize,
    pub name: String,
    pub position: Coord,
    pub rotation: i32,
    #[serde(default)]
    pub mirror: u8,
    pub role: Option<MansionPart>,
    pub floor: Option<u8>,
    #[serde(default)]
    pub overgrowth: Vec<u16>,
    pub min: Option<Coord>,
    pub max: Option<Coord>,
    pub position_known: Option<bool>,
    #[serde(default)]
    pub end_portal_room: bool,
    pub portal_eyes: Option<u8>,
}

#[derive(Deserialize, Default)]
pub(crate) struct Pack {
    pub templates: HashMap<String, Template>,
    #[serde(rename = "textureColors")]
    pub colors: HashMap<String, [f32; 3]>,
}

#[derive(Deserialize)]
pub(crate) struct Template {
    pub size: Position,
    pub palette: Vec<State>,
    pub blocks: Vec<[i32; 4]>,
    #[serde(rename = "overwriteAir")]
    pub overwrite_air: bool,
}

#[derive(Deserialize)]
pub(crate) struct State {
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct FixedItem {
    pub id: String,
    pub count: u32,
    #[serde(default)]
    pub enchantments: Vec<Enchantment>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MansionPart {
    Exterior,
    Corridor,
    Partition,
    Room,
    Secret,
    Stairs,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContainerKind {
    #[default]
    Chest,
    Barrel,
    Dispenser,
    DecoratedPot,
    TrappedChest,
    SuspiciousGravel,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum LandmarkKind {
    Vault,
    OminousVault,
    TrialSpawner,
    Spawner,
    Chest,
    Barrel,
    Mob,
    DiamondBlock,
    LapisBlock,
    Tnt,
    GoldBlock,
    ElderGuardian,
    SpongeRoom,
    UnseededChest,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Landmark {
    #[serde(rename = "type")]
    pub kind: LandmarkKind,
    pub piece: usize,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub table: Option<String>,
    pub mob: Option<String>,
    /// Number of blocks at the location, when determined by the engine.
    pub amount: Option<u32>,
}

/// A seeded inventory or fixed template contents, including pots and dispensers.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    pub id: u32,
    pub piece: usize,
    #[serde(default, rename = "type")]
    pub kind: ContainerKind,
    pub x: i32,
    pub y: Option<i32>,
    pub z: i32,
    pub table: Option<String>,
    #[serde(default)]
    pub estimated: bool,
    #[serde(default, rename = "fixedItems")]
    pub fixed: Vec<FixedItem>,
    /// Keep the worker's unsigned decimal representation across the JSON boundary.
    #[serde(skip_serializing)]
    pub(super) loot_seed: Option<String>,
}

impl Container {
    pub fn rare_archaeology(&self) -> bool {
        self.kind == ContainerKind::SuspiciousGravel
            && self.table.as_deref() == Some("archaeology/trail_ruins_rare")
    }
}
