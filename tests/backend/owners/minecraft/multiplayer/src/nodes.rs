// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn probe(node: Node) -> Probe {
    Probe {
        node,
        latency: Ok(Duration::from_millis(20)),
        checked: Instant::now(),
        last_success: None,
    }
}

#[test]
fn a_success_expires_with_the_network_dns_mode_or_probe_age() {
    let probes = Probes::default();
    let dns = DnsResolution::Doh;
    let selected = Node::CATALOG[4];
    let mut result = probe(selected);
    *probes.0.lock().unwrap() = Some(Cache {
        network: 1,
        dns,
        results: vec![result],
    });
    probes.succeeded(selected);
    assert!(
        probes.cached(Some(1), dns).unwrap()[0]
            .last_success
            .is_some()
    );
    assert!(probes.cached(Some(1), DnsResolution::System).is_none());
    assert!(probes.cached(Some(2), dns).is_none());
    assert!(probes.cached(None, dns).is_none());
    result.checked -= Duration::from_secs(300);
    *probes.0.lock().unwrap() = Some(Cache {
        network: 1,
        dns,
        results: vec![result],
    });
    assert!(result.is_stale());
    assert!(probes.cached(Some(1), dns).is_none());
}

#[test]
fn builtins_are_never_duplicated_and_failed_manual_choices_require_user_action() {
    let mut results = Node::CATALOG.map(probe);
    let choice = results[4].node;
    assert_eq!(candidates(&results, None).unwrap(), [choice]);
    assert_eq!(candidates(&results, Some(choice)).unwrap(), [choice]);
    results[4].latency = Err(ProbeFailure::Connection);
    assert_eq!(
        candidates(&results, Some(choice)),
        Err(crate::Failure::Node)
    );
    assert!(candidates(&results, None).unwrap().is_empty());
}

#[test]
fn a_selected_builtin_is_preserved_even_when_an_extra_is_available() {
    let mut results = Node::CATALOG.map(probe);
    let builtin = results[0].node;
    assert_eq!(candidates(&results, Some(builtin)).unwrap(), [builtin]);
    results[0].latency = Err(ProbeFailure::NonPublic);
    assert_eq!(
        candidates(&results, Some(builtin)),
        Err(crate::Failure::Node)
    );
    assert_eq!(candidates(&results, None).unwrap(), [results[4].node]);
}
