// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Walk the required release graph in batches, preserving the catalog's order.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{DependencyRelease, Provider, RequiredDependency, ResolvedDependency, VersionSummary};

/// Match the instance installation planner's bound on remote expansion.
const MAX_REQUIREMENTS: usize = 256;

type Cache = BTreeMap<RequiredDependency, ResolvedDependency>;

struct Pass {
    selected: Vec<RequiredDependency>,
    missing: Vec<RequiredDependency>,
    pins: Result<(), String>,
}

pub(super) async fn resolve(
    provider: Provider,
    root: &VersionSummary,
    lookup: impl AsyncFn(Vec<RequiredDependency>) -> Result<Vec<ResolvedDependency>, String>,
) -> Result<Vec<ResolvedDependency>, String> {
    let mut cache = Cache::new();
    let mut selected = Vec::new();
    // A later pin can replace an unpinned release. Rewalk from the root so dependencies
    // of the superseded release disappear, without repeating any catalog lookups.
    // Allow a final selection and stability check after the deepest possible lookup.
    for _ in 0..MAX_REQUIREMENTS + 2 {
        let pass = walk(provider, root, &selected, &cache)?;
        if pass.missing.is_empty() && selected == pass.selected {
            // Only the stable graph can reject a pin. Earlier passes still visit
            // dependencies of releases that another branch of the graph replaces.
            pass.pins?;
            return Ok(selected
                .iter()
                .filter_map(|key| cache.get(key).cloned())
                .collect());
        }
        selected = pass.selected;
        let missing = pass.missing;
        if missing.is_empty() {
            continue;
        }
        let rows = lookup(missing.clone()).await?;
        if rows.len() != missing.len() {
            return Err("The catalog returned an incomplete dependency list.".into());
        }
        cache.extend(missing.into_iter().zip(rows));
    }
    Err("The required releases could not be reconciled.".into())
}

fn walk(
    provider: Provider,
    root: &VersionSummary,
    previous: &[RequiredDependency],
    cache: &Cache,
) -> Result<Pass, String> {
    let previous: BTreeMap<_, _> = previous
        .iter()
        .filter_map(|key| cache.get(key))
        .map(|row| (row.key(), row))
        .collect();
    let mut queue: VecDeque<_> = root.dependencies.iter().collect();
    let mut seen = BTreeSet::new();
    let mut missing = Vec::new();
    let mut chosen = BTreeMap::new();
    let mut order = Vec::new();
    let mut pins = Ok(());
    while let Some(need) = queue.pop_front() {
        if need.provider != provider || !seen.insert(need) {
            continue;
        }
        if seen.len() > MAX_REQUIREMENTS {
            return Err("Too many required dependencies.".into());
        }
        let row = cache.get(need);
        let project = row
            .map_or(need, |row| &row.dependency)
            .project_id
            .as_deref();
        if project == Some(&root.project_id) {
            pins = pins.and(check_pin(&root.project_id, &root.id, need));
            continue;
        }
        let Some(row) = row else {
            missing.push(need.clone());
            continue;
        };
        let key = row.key();
        if let Some(existing) = chosen.get_mut(&key) {
            pins = pins.and(prefer_pin(existing, need, &row.name));
            continue;
        }
        chosen.insert(key.clone(), need);
        let active = previous.get(&key).copied().unwrap_or(row);
        if let DependencyRelease::Compatible(version) = &active.release {
            queue.extend(&version.dependencies);
        }
        order.push(key);
    }
    let selected = order
        .into_iter()
        .filter_map(|key| chosen.remove(&key).cloned())
        .collect();
    Ok(Pass {
        selected,
        missing,
        pins,
    })
}

fn prefer_pin<'a>(
    existing: &mut &'a RequiredDependency,
    need: &'a RequiredDependency,
    name: &str,
) -> Result<(), String> {
    if let Some(id) = &existing.version_id {
        return check_pin(name, id, need);
    }
    if need.version_id.is_some() {
        *existing = need;
    }
    Ok(())
}

fn check_pin(name: &str, selected: &str, need: &RequiredDependency) -> Result<(), String> {
    if let Some(pin) = &need.version_id
        && pin != selected
    {
        return Err(format!(
            "Conflicting releases for {name}: {selected} and {pin}."
        ));
    }
    Ok(())
}
