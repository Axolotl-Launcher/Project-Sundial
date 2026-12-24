// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network::minecraft_status::{lan, rooms};
use futures::{StreamExt, stream};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Node {
    pub id: &'static str,
    pub operator: &'static str,
    pub source: &'static str,
    pub endpoint: &'static str,
    pub builtin: bool,
}
const SOURCE: &str = "https://github.com/burningtnt/Terracotta/releases/tag/v0.4.2";
impl Node {
    pub const CATALOG: [Self; 5] = [
        Self {
            id: "et1",
            operator: "EasyTier",
            source: SOURCE,
            endpoint: "tcp://public.easytier.top:11010",
            builtin: true,
        },
        Self {
            id: "et2",
            operator: "EasyTier",
            source: SOURCE,
            endpoint: "tcp://public2.easytier.cn:54321",
            builtin: true,
        },
        Self {
            id: "zk1",
            operator: "Zkitefly",
            source: SOURCE,
            endpoint: "https://etnode.zkitefly.eu.org/node1",
            builtin: true,
        },
        Self {
            id: "zk2",
            operator: "Zkitefly",
            source: SOURCE,
            endpoint: "https://etnode.zkitefly.eu.org/node2",
            builtin: true,
        },
        Self {
            id: "chino",
            operator: "ChinoKou",
            source: "https://et.chinokou.cn",
            endpoint: "tcp://et-node.chinokou.cn:11010",
            builtin: false,
        },
    ];
    pub fn lookup(id: &str) -> Option<Self> {
        Self::CATALOG.into_iter().find(|node| node.id == id)
    }
}

#[derive(Clone, Copy)]
pub struct Probe {
    pub node: Node,
    pub latency: Option<Duration>,
    pub checked: Instant,
    pub last_success: Option<Instant>,
}

#[derive(Clone, Default)]
pub struct Probes(Arc<Mutex<Option<Cache>>>);
struct Cache {
    network: u64,
    results: Vec<Probe>,
}

impl Probes {
    pub async fn test(&self, force: bool) -> Vec<Probe> {
        let network = lan::network_id();
        if !force && let Some(results) = self.cached(network) {
            return results;
        }
        let previous = self.cached(network).unwrap_or_default();
        let mut results = stream::iter(Node::CATALOG)
            .map(check)
            .buffer_unordered(4)
            .collect::<Vec<_>>()
            .await;
        for p in &mut results {
            p.last_success = previous
                .iter()
                .find(|old| old.node == p.node)
                .and_then(|old| old.last_success);
        }
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        *cache = network.map(|network| Cache {
            network,
            results: results.clone(),
        });
        results
    }
    pub fn recent(&self) -> Vec<Probe> {
        self.cached(lan::network_id()).unwrap_or_default()
    }
    fn cached(&self, network: Option<u64>) -> Option<Vec<Probe>> {
        let guard = self.0.lock().ok()?;
        let cache = guard.as_ref()?;
        (cache.network == network?
            && cache
                .results
                .iter()
                .all(|r| r.checked.elapsed() < Duration::from_secs(300)))
        .then(|| cache.results.clone())
    }
    pub fn succeeded(&self, selected: Node) {
        if let Ok(mut cache) = self.0.lock()
            && let Some(entry) = cache
                .as_mut()
                .and_then(|c| c.results.iter_mut().find(|r| r.node == selected))
        {
            entry.last_success = Some(Instant::now());
        }
    }
}

async fn check(node: Node) -> Probe {
    let start = Instant::now();
    let latency = rooms::probe(node.endpoint).await.then(|| start.elapsed());
    Probe {
        node,
        latency,
        checked: Instant::now(),
        last_success: None,
    }
}

pub(super) fn candidates(
    probes: &[Probe],
    manual: Option<Node>,
) -> Result<Vec<Node>, crate::Failure> {
    let mut ranked = probes
        .iter()
        .filter(|p| p.latency.is_some())
        .collect::<Vec<_>>();
    if let Some(node) = manual {
        if !ranked.iter().any(|p| p.node == node) {
            return Err(crate::Failure::Node);
        }
        return Ok(vec![node]);
    }
    ranked.sort_by_key(|p| (p.last_success.is_none(), p.latency));
    let mut selected: Vec<Node> = vec![];
    for probe in ranked {
        if !probe.node.builtin && !selected.iter().any(|n| n.operator == probe.node.operator) {
            selected.push(probe.node);
        }
        if selected.len() == 2 {
            break;
        }
    }
    Ok(selected)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/multiplayer/src/nodes.rs"]
mod tests;
