// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Roll inventories using the placement seeds returned by the worker.

use super::Container;
pub use super::native::Enchantment;
use crate::{
    DataDir, Marker, Renderer, World,
    query::{Query, QueryError},
};
use axlauncher_worker::seed_map::QueryScope;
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

/// Keep even the most verbose supported tables well below the worker frame limit.
const LOOT_BATCH: usize = 64;

enum Roll<'a> {
    Local(Result<Loot, QueryError>),
    Named {
        name: &'a str,
        seed: &'a str,
        estimated: bool,
    },
}

fn plan(container: &Container) -> Roll<'_> {
    if !container.fixed.is_empty() {
        return Roll::Local(Ok(fixed_loot(container)));
    }
    match (&container.table, &container.loot_seed) {
        (Some(name), Some(seed))
            if !name.is_empty()
                && name.len() <= 256
                && !name.contains('\0')
                && seed.len() <= 20
                && seed.as_bytes().first().is_some_and(u8::is_ascii_digit)
                && seed.parse::<u64>().is_ok() =>
        {
            Roll::Named {
                name,
                seed,
                estimated: container.estimated,
            }
        }
        _ => Roll::Local(Err(QueryError::MissingLoot)),
    }
}

fn decode(value: serde_json::Value, estimated: bool) -> Result<Loot, QueryError> {
    let mut loot: Loot = serde_json::from_value(value).map_err(|_| QueryError::InvalidReply)?;
    loot.estimated = estimated;
    loot.items = merge(loot.items);
    Ok(loot)
}

/// A missing reply must never shift the remaining loot into the wrong container.
fn assemble(
    rolls: Vec<Roll<'_>>,
    expected: usize,
    reply: Result<serde_json::Value, QueryError>,
) -> Vec<Result<Loot, QueryError>> {
    let mut named = reply.and_then(|value| match value {
        serde_json::Value::Array(items) if items.len() == expected => Ok(items.into_iter()),
        _ => Err(QueryError::InvalidReply),
    });
    rolls
        .into_iter()
        .map(|roll| match roll {
            Roll::Local(result) => result,
            Roll::Named { estimated, .. } => {
                let rows = named.as_mut().map_err(|error| *error)?;
                let row = rows.next().ok_or(QueryError::InvalidReply)?;
                decode(row, estimated)
            }
        })
        .collect()
}

impl Renderer {
    /// Generates one container's loot. Fixed template contents need no engine call.
    pub async fn loot(
        &self,
        root: &DataDir,
        world: World,
        _marker: Marker,
        container: &Container,
    ) -> Result<Loot, QueryError> {
        let query = Query::start("seed_map.loot");
        let result = self.roll(root, world, &query.scope, container).await;
        query.resolve(result)
    }

    async fn roll(
        &self,
        root: &DataDir,
        world: World,
        scope: &QueryScope,
        container: &Container,
    ) -> Result<Loot, QueryError> {
        match plan(container) {
            Roll::Local(result) => result,
            Roll::Named {
                name,
                seed,
                estimated,
            } => {
                let mut command = world.command("loot");
                command["name"] = name.into();
                command["loot_seed"] = seed.into();
                let value = self
                    .0
                    .call_traced(root, command, scope)
                    .await
                    .map_err(|_| QueryError::Unavailable)?;
                decode(value, estimated)
            }
        }
    }

    /// Rolls independent inventories in bounded groups. There is one result per
    /// input in the original order, including fixed, missing and unsupported entries.
    pub async fn loot_many(
        &self,
        root: &DataDir,
        world: World,
        _marker: Marker,
        containers: &[Container],
    ) -> Vec<Result<Loot, QueryError>> {
        let query = Query::start("seed_map.loot_many");
        let mut results = Vec::with_capacity(containers.len());
        for group in containers.chunks(LOOT_BATCH) {
            results.extend(self.loot_group(root, world, &query.scope, group).await);
        }
        query.finish(
            results
                .iter()
                .find_map(|result| result.as_ref().err().copied()),
        );
        results
    }

    async fn loot_group(
        &self,
        root: &DataDir,
        world: World,
        scope: &QueryScope,
        group: &[Container],
    ) -> Vec<Result<Loot, QueryError>> {
        if let [only] = group {
            return vec![self.roll(root, world, scope, only).await];
        }
        let rolls = group.iter().map(plan).collect::<Vec<_>>();
        let names = rolls
            .iter()
            .filter_map(|roll| match roll {
                Roll::Named { name, seed, .. } => {
                    Some(serde_json::json!({"name": name, "loot_seed": seed}))
                }
                Roll::Local(_) => None,
            })
            .collect::<Vec<_>>();
        let expected = names.len();
        let reply = if names.is_empty() {
            Ok(serde_json::Value::Array(names))
        } else {
            let mut command = world.command("loot_batch");
            command["rolls"] = names.into();
            self.0
                .call_traced(root, command, scope)
                .await
                .map_err(|_| QueryError::Unavailable)
        };
        assemble(rolls, expected, reply)
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/lab/seed_map/src/structure/loot.rs"]
mod tests;
