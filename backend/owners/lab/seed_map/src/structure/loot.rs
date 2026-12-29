// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Roll a single inventory using the placement seed returned by the worker.

use super::Container;
use crate::{DataDir, Marker, Renderer, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Loot {
    pub supported: bool,
    pub estimated: bool,
    pub truncated: bool,
    pub items: Vec<LootItem>,
    pub unresolved_tables: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct LootItem {
    pub id: String,
    pub count: u32,
    #[serde(default)]
    pub enchantments: Vec<Enchantment>,
    #[serde(default)]
    pub effect: Option<String>,
    #[serde(default)]
    pub duration: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Enchantment {
    pub id: String,
    pub level: u32,
}

impl LootItem {
    /// Stacks merge when everything but the count matches.
    fn same_kind(&self, other: &Self) -> bool {
        let mut mine = self.enchantments.clone();
        let mut theirs = other.enchantments.clone();
        mine.sort();
        theirs.sort();
        self.id == other.id
            && mine == theirs
            && self.effect == other.effect
            && self.duration == other.duration
    }
}

/// Merges equal stacks in first-seen order, as the original loot list did.
pub fn merge(items: Vec<LootItem>) -> Vec<LootItem> {
    let mut merged: Vec<LootItem> = Vec::new();
    for item in items {
        match merged.iter_mut().find(|known| known.same_kind(&item)) {
            Some(known) => known.count += item.count,
            None => merged.push(item),
        }
    }
    merged
}

fn fixed_loot(container: &Container) -> Loot {
    let items = container.fixed.iter().map(|item| LootItem {
        id: item.id.clone(),
        count: item.count,
        enchantments: item.enchantments.clone(),
        effect: None,
        duration: None,
    });
    Loot {
        supported: true,
        items: items.collect(),
        ..Loot::default()
    }
}

impl Renderer {
    /// Generates one container's loot; fixed template contents need no engine call.
    pub async fn loot(
        &self,
        root: &DataDir,
        world: World,
        marker: Marker,
        container: &Container,
    ) -> Result<Loot, String> {
        if !container.fixed.is_empty() {
            return Ok(fixed_loot(container));
        }
        let (Some(table), Some(seed)) = (&container.table, &container.loot_seed) else {
            return Err(format!(
                "Missing loot data for {:?} container {}",
                marker.kind, container.id
            ));
        };
        let mut command = world.command("loot");
        command["name"] = table.as_str().into();
        command["loot_seed"] = seed.as_str().into();
        let reply = self.0.call(root, command).await?;
        let mut loot: Loot = serde_json::from_value(reply).map_err(|error| error.to_string())?;
        loot.estimated = container.estimated;
        loot.items = merge(loot.items);
        Ok(loot)
    }
}
