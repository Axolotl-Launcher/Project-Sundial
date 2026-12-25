// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A release-scoped graph. Edges keep their own kind even when projects are shared.

use super::{Children, RelatedProject, RelationKind, Release};
use axlauncher_core::desktop::content_catalog::Relation;
use std::collections::BTreeSet;

// Bound both artwork and line rendering for unusually large packs.
const MAX_NODES: usize = 128;
const MAX_EDGES: usize = 512;

#[derive(Clone)]
pub(super) struct Project {
    pub id: Option<String>,
    pub name: String,
    pub icon_url: Option<String>,
}

pub(super) struct Node {
    pub project: Project,
    pub pin: Option<String>,
    pub state: Resolution,
}

pub(super) enum Resolution {
    Unloaded,
    Loaded(String),
    NoMatch,
    Failed,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Edge {
    pub from: usize,
    pub to: usize,
    pub kind: RelationKind,
}

pub(super) struct Graph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    pub limited: bool,
}

impl Graph {
    pub fn new(root: Project, version: &Release, rows: &[RelatedProject]) -> Self {
        let mut graph = Self {
            nodes: vec![Node {
                project: root,
                pin: Some(version.id.clone()),
                state: Resolution::Loaded(version.label()),
            }],
            edges: Vec::new(),
            limited: false,
        };
        graph.connect(0, rows);
        graph
    }

    pub fn node(&self, index: usize) -> &Node {
        &self.nodes[index]
    }

    pub fn restore(&mut self, row: &RelatedProject, children: &Children) {
        if let Some(index) = self.find(row).filter(|&index| index != 0) {
            self.receive(index, Ok(children.clone()));
        }
    }

    pub fn retry_failed(&mut self) {
        for node in self
            .nodes
            .iter_mut()
            .filter(|n| matches!(n.state, Resolution::Failed))
        {
            node.state = Resolution::Unloaded;
        }
    }

    fn connect(&mut self, from: usize, rows: &[RelatedProject]) {
        for row in rows {
            self.add_edge(from, row);
        }
    }

    fn add_edge(&mut self, from: usize, row: &RelatedProject) {
        if self.edges.len() >= MAX_EDGES {
            self.limited = true;
            return;
        }
        let Some(to) = self.index(row) else {
            // Later rows can still link projects already in the graph.
            self.limited = true;
            return;
        };
        let edge = Edge {
            from,
            to,
            kind: row.relation.kind,
        };
        if from != to && !self.edges.contains(&edge) {
            self.edges.push(edge);
        }
    }

    fn find(&self, row: &RelatedProject) -> Option<usize> {
        let pin = &row.relation.version_id;
        if row.id == self.nodes[0].project.id && pin.is_none() {
            return Some(0);
        }
        self.nodes
            .iter()
            .position(|node| node.project.id == row.id && node.pin == *pin)
    }

    fn index(&mut self, row: &RelatedProject) -> Option<usize> {
        if let Some(index) = self.find(row) {
            return Some(index);
        }
        if self.nodes.len() >= MAX_NODES {
            return None;
        }
        let index = self.nodes.len();
        self.nodes.push(Node {
            project: Project {
                id: row.id.clone(),
                name: row.name.clone(),
                icon_url: row.icon_url.clone(),
            },
            pin: row.relation.version_id.clone(),
            state: Resolution::Unloaded,
        });
        Some(index)
    }

    pub fn receive(&mut self, index: usize, result: Result<Children, String>) {
        self.nodes[index].state = match result {
            Ok(Some((number, rows))) => {
                self.connect(index, &rows);
                Resolution::Loaded(number)
            }
            Ok(None) => Resolution::NoMatch,
            Err(error) => {
                tracing::debug!(%error, "Could not resolve a dependency graph branch");
                Resolution::Failed
            }
        };
    }

    pub fn relation(&self, edge: Edge) -> Relation {
        let node = &self.nodes[edge.to];
        Relation {
            kind: edge.kind,
            project_id: node.project.id.clone(),
            version_id: node.pin.clone(),
        }
    }

    pub fn kinds(&self, depth: u8) -> BTreeSet<RelationKind> {
        self.edges
            .iter()
            .filter(|e| e.from == 0 || depth == 2)
            .map(|e| e.kind)
            .collect()
    }

    pub fn branches(&self, hidden: &BTreeSet<RelationKind>) -> impl Iterator<Item = Edge> {
        self.edges.iter().copied().filter(move |e| {
            e.from == 0 && e.kind != RelationKind::Incompatible && !hidden.contains(&e.kind)
        })
    }

    pub fn visible(&self, depth: u8, hidden: &BTreeSet<RelationKind>, query: &str) -> Vec<Edge> {
        if depth == 0 {
            return Vec::new();
        }
        let parents = self
            .branches(hidden)
            .map(|edge| edge.to)
            .collect::<BTreeSet<_>>();
        let mut edges: Vec<_> = self
            .edges
            .iter()
            .copied()
            .filter(|e| {
                !hidden.contains(&e.kind)
                    && (e.from == 0 || (depth == 2 && parents.contains(&e.from)))
            })
            .collect();
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return edges;
        }
        // Keep the path from the root to each matching dependency.
        let matches = |index: usize| {
            let project = &self.nodes[index].project;
            index != 0
                && (project.name.to_lowercase().contains(&query)
                    || project
                        .id
                        .as_ref()
                        .is_some_and(|id| id.to_lowercase().contains(&query)))
        };
        let ancestors = edges
            .iter()
            .filter(|e| matches(e.to))
            .map(|e| e.from)
            .collect::<BTreeSet<_>>();
        edges.retain(|e| matches(e.to) || (e.from == 0 && ancestors.contains(&e.to)));
        edges
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/discover/sidebar/dependencies/graph.rs"]
mod tests;
