// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::row;
use super::*;

fn graph(rows: &[RelatedProject]) -> Graph {
    Graph::new(
        Project {
            id: Some("root".into()),
            name: "Root".into(),
            icon_url: None,
        },
        &Release {
            id: "v1".into(),
            number: "1.0".into(),
            target: None,
            links: Vec::new(),
        },
        rows,
    )
}

#[test]
fn search_keeps_each_visible_path_to_a_shared_dependency() {
    let mut required = row("a");
    required.relation.kind = RelationKind::Required;
    let mut graph = graph(&[required, row("b")]);
    for index in [2, 1] {
        graph.receive(
            index,
            Ok(Some(("v2".into(), vec![row("common"), row("root")]))),
        );
    }
    assert_eq!(graph.nodes.len(), 4);
    let mut hidden = BTreeSet::new();
    assert!(graph.visible(0, &hidden, "").is_empty());
    assert_eq!(graph.visible(1, &hidden, "").len(), 2);
    assert_eq!(graph.visible(2, &hidden, "").len(), 6);
    assert_eq!(graph.visible(2, &hidden, " COMMON ").len(), 4);
    hidden.insert(RelationKind::Required);
    let path = graph.visible(2, &hidden, "common");
    assert_eq!(
        path.iter()
            .map(|edge| (edge.from, edge.to))
            .collect::<Vec<_>>(),
        [(0, 2), (2, 3)]
    );
    assert!(graph.visible(2, &hidden, "unrelated").is_empty());
}

#[test]
fn pins_and_relationships_are_distinct_and_conflicts_do_not_expand() {
    let mut pinned = row("a");
    pinned.relation.version_id = Some("pin".into());
    let mut conflict = row("a");
    conflict.relation.kind = RelationKind::Incompatible;
    let graph = graph(&[pinned.clone(), pinned, row("a"), conflict]);
    assert_eq!(graph.nodes.len(), 3);
    assert_eq!(graph.edges.len(), 3);
    assert_eq!(
        graph.relation(graph.edges[0]).version_id.as_deref(),
        Some("pin")
    );
    assert_eq!(graph.branches(&BTreeSet::new()).count(), 2);
    assert_eq!(
        graph
            .branches(&BTreeSet::from([RelationKind::Optional]))
            .count(),
        0
    );
}

#[test]
fn partial_failures_keep_the_other_branches_and_support_retry() {
    let mut graph = graph(&[row("a"), row("b")]);
    graph.receive(1, Err("offline".into()));
    graph.receive(2, Ok(None));
    assert!(matches!(graph.nodes[1].state, Resolution::Failed));
    assert!(matches!(graph.nodes[2].state, Resolution::NoMatch));
    graph.receive(1, Ok(Some(("1.1".into(), vec![row("child")]))));
    assert_eq!(graph.visible(2, &BTreeSet::new(), "").len(), 3);
}

#[test]
fn large_graphs_are_bounded_and_explicitly_marked_as_partial() {
    let rows = (0..MAX_NODES + 2)
        .map(|i| row(&i.to_string()))
        .collect::<Vec<_>>();
    let graph = graph(&rows);
    assert!(graph.limited);
    assert_eq!(graph.nodes.len(), MAX_NODES);
    assert_eq!(graph.edges.len(), MAX_NODES - 1);
}

#[test]
fn a_rejected_node_does_not_hide_later_links_to_known_projects() {
    let mut rows = (0..MAX_NODES)
        .map(|i| row(&i.to_string()))
        .collect::<Vec<_>>();
    let mut required = row("0");
    required.relation.kind = RelationKind::Required;
    rows.push(required);
    let mut graph = graph(&rows);
    assert!(graph.limited);
    assert_eq!(graph.nodes.len(), MAX_NODES);
    assert!(graph.edges.contains(&Edge {
        from: 0,
        to: 1,
        kind: RelationKind::Required,
    }));
    graph.receive(1, Ok(Some(("v2".into(), vec![row("new"), row("1")]))));
    assert!(graph.edges.contains(&Edge {
        from: 1,
        to: 2,
        kind: RelationKind::Optional,
    }));
    assert_eq!(graph.nodes.len(), MAX_NODES);
}

#[test]
fn dense_graphs_stop_adding_links_at_the_edge_limit() {
    let rows = (0..24).map(|i| row(&i.to_string())).collect::<Vec<_>>();
    let mut graph = graph(&rows);
    for index in 1..=rows.len() {
        graph.receive(index, Ok(Some(("v2".into(), rows.clone()))));
    }
    assert!(graph.limited);
    assert_eq!(graph.edges.len(), MAX_EDGES);
    assert_eq!(graph.nodes.len(), rows.len() + 1);
    assert!(matches!(
        graph.node(rows.len()).state,
        Resolution::Loaded(_)
    ));
}
