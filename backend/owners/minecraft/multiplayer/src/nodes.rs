// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::ProbeFailure;
use axlauncher_network::{
    DnsResolution,
    minecraft_status::{lan, rooms::NodeProber},
};
use futures::{StreamExt, stream};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Time a multiplayer node probe stays fresh.
const PROBE_TTL: std::time::Duration = Duration::from_secs(300);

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
    pub latency: Result<Duration, ProbeFailure>,
    pub checked: Instant,
    pub last_success: Option<Instant>,
}

impl Probe {
    pub fn is_stale(&self) -> bool {
        self.checked.elapsed() >= PROBE_TTL
    }
}

#[derive(Clone, Default)]
pub struct Probes(Arc<Mutex<Option<Cache>>>);
struct Cache {
    network: u64,
    dns: DnsResolution,
    results: Vec<Probe>,
}

impl Probes {
    pub async fn refresh(&self, dns: DnsResolution, mut report: impl FnMut(Probe)) -> Vec<Probe> {
        let network = lan::network_id();
        let previous = self.cached(network, dns).unwrap_or_default();
        // A cancelled retest must not let a later join reuse the old results.
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let prober = NodeProber::new(dns);
        let mut checks = stream::iter(Node::CATALOG)
            .map(|node| check(&prober, node))
            .buffer_unordered(4);
        let mut results = Vec::with_capacity(Node::CATALOG.len());
        while let Some(mut p) = checks.next().await {
            p.last_success = previous
                .iter()
                .find(|old| old.node == p.node)
                .and_then(|old| old.last_success);
            report(p);
            results.push(p);
        }
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        *cache = network.map(|network| Cache {
            network,
            dns,
            results: results.clone(),
        });
        results
    }
    pub fn recent(&self, dns: DnsResolution) -> Option<Vec<Probe>> {
        self.cached(lan::network_id(), dns)
    }
    fn cached(&self, network: Option<u64>, dns: DnsResolution) -> Option<Vec<Probe>> {
        let guard = self.0.lock().ok()?;
        let cache = guard.as_ref()?;
        (cache.network == network?
            && cache.dns == dns
            && !cache.results.iter().any(Probe::is_stale))
        .then(|| cache.results.clone())
    }
    pub(super) fn succeeded(&self, selected: Node) {
        if let Ok(mut cache) = self.0.lock()
            && let Some(entry) = cache
                .as_mut()
                .and_then(|c| c.results.iter_mut().find(|r| r.node == selected))
        {
            entry.last_success = Some(Instant::now());
        }
    }
}

async fn check(prober: &Result<NodeProber, ProbeFailure>, node: Node) -> Probe {
    let start = Instant::now();
    let latency = match prober {
        Ok(client) => client.probe(node.endpoint).await.map(|()| start.elapsed()),
        Err(error) => Err(*error),
    };
    Probe {
        node,
        latency,
        checked: Instant::now(),
        last_success: None,
    }
}

pub(super) fn host_nodes(
    probes: &[Probe],
    manual: Option<Node>,
) -> Result<Vec<Node>, crate::Failure> {
    let ranked = reachable(probes);
    if let Some(node) = manual {
        return ranked
            .contains(&node)
            .then(|| vec![node])
            .ok_or(crate::Failure::Node);
    }
    let mut selected = extras(&ranked);
    if let Some(best) = ranked.first().filter(|node| node.builtin) {
        selected.insert(0, *best);
    }
    Ok(selected)
}

pub(super) fn guest_nodes(probes: &[Probe], suggestion: Option<Node>) -> Vec<Node> {
    let ranked = reachable(probes);
    if let Some(node) = suggestion.filter(|node| ranked.contains(node)) {
        return vec![node];
    }
    extras(&ranked)
}

fn reachable(probes: &[Probe]) -> Vec<Node> {
    let mut ranked = probes
        .iter()
        .filter(|p| p.latency.is_ok())
        .collect::<Vec<_>>();
    ranked.sort_by_key(|p| (p.last_success.is_none(), p.latency.ok()));
    ranked.into_iter().map(|p| p.node).collect()
}

fn extras(ranked: &[Node]) -> Vec<Node> {
    let mut selected: Vec<Node> = vec![];
    for node in ranked {
        if !node.builtin && !selected.iter().any(|n| n.operator == node.operator) {
            selected.push(*node);
        }
        if selected.len() == 2 {
            break;
        }
    }
    selected
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/multiplayer/src/nodes.rs"]
mod tests;
