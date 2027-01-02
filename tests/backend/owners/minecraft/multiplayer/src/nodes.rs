// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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
    assert_eq!(guest_nodes(&results, None), [choice]);
    assert_eq!(host_nodes(&results, Some(choice)).unwrap(), [choice]);
    results[4].latency = Err(ProbeFailure::Connection);
    assert_eq!(
        host_nodes(&results, Some(choice)),
        Err(crate::Failure::Node)
    );
    assert!(guest_nodes(&results, None).is_empty());
}

#[test]
fn a_selected_builtin_is_preserved_even_when_an_extra_is_available() {
    let mut results = Node::CATALOG.map(probe);
    let builtin = results[0].node;
    assert_eq!(host_nodes(&results, Some(builtin)).unwrap(), [builtin]);
    results[0].latency = Err(ProbeFailure::NonPublic);
    assert_eq!(
        host_nodes(&results, Some(builtin)),
        Err(crate::Failure::Node)
    );
    assert_eq!(guest_nodes(&results, None), [results[4].node]);
}

#[test]
fn an_unreachable_hint_falls_back_but_a_manual_choice_remains_strict() {
    let mut results = Node::CATALOG.map(probe);
    let builtin = results[0].node;
    let extra = results[4].node;
    assert_eq!(host_nodes(&results, Some(extra)).unwrap(), [extra]);
    results[0].latency = Err(ProbeFailure::Timeout);
    assert_eq!(guest_nodes(&results, Some(builtin)), [extra]);
    assert_eq!(
        host_nodes(&results, Some(builtin)),
        Err(crate::Failure::Node)
    );
    results[4].latency = Err(ProbeFailure::Connection);
    assert!(guest_nodes(&results, Some(extra)).is_empty());
    assert!(guest_nodes(&[], Some(extra)).is_empty());
}
