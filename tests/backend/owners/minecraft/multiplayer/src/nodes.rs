// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn probe(node: Node) -> Probe {
    Probe {
        node,
        latency: Some(Duration::from_millis(20)),
        checked: Instant::now(),
        last_success: None,
    }
}

#[test]
fn a_cached_network_and_manual_choice_do_not_follow_network_changes() {
    let probes = Probes::default();
    let selected = Node::CATALOG[4];
    let mut result = probe(selected);
    *probes.0.lock().unwrap() = Some(Cache {
        network: 1,
        results: vec![result],
    });
    probes.succeeded(selected);
    assert!(probes.cached(Some(1)).unwrap()[0].last_success.is_some());
    assert!(probes.cached(Some(2)).is_none());
    assert!(probes.cached(None).is_none());
    result.checked -= Duration::from_secs(301);
    *probes.0.lock().unwrap() = Some(Cache {
        network: 1,
        results: vec![result],
    });
    assert!(probes.cached(Some(1)).is_none());
}

#[test]
fn builtins_are_never_duplicated_and_failed_manual_choices_require_user_action() {
    let mut results = Node::CATALOG.map(probe);
    let choice = results[4].node;
    assert_eq!(candidates(&results, None).unwrap(), [choice]);
    assert_eq!(candidates(&results, Some(choice)).unwrap(), [choice]);
    results[4].latency = None;
    assert_eq!(
        candidates(&results, Some(choice)),
        Err(crate::Failure::Node)
    );
    assert!(candidates(&results, None).unwrap().is_empty());
}
