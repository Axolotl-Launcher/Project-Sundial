// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::session::Misses;
use super::*;
use crate::desktop::events::DesktopLifecycle;
use std::num::NonZeroU16;

#[test]
fn a_room_recovers_after_sporadic_misses_and_stops_after_three_in_a_row() {
    let mut misses = Misses::default();
    let mut view = Snapshot::default();
    assert_eq!(misses.observe(false, Failure::Lost), Ok(false));
    view.refresh_status(false);
    assert_eq!(view.phase, Phase::Degraded);
    assert_eq!(misses.observe(true, Failure::Lost), Ok(true));
    view.refresh_status(true);
    assert_eq!(view.phase, Phase::Active);
    assert_eq!(misses.observe(false, Failure::Lost), Ok(false));
    assert_eq!(misses.helper(Ok(())), Ok(true));
    assert_eq!(misses.observe(false, Failure::Lost), Ok(false));
    assert_eq!(misses.observe(false, Failure::Lost), Err(Failure::Lost));
}

#[test]
fn looking_for_a_world_does_not_interrupt_or_claim_a_room_operation() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut request = Attempt::begin(&events, false).unwrap();
    for port in [None, NonZeroU16::new(25565)] {
        assert!(matches!(events.discover_world(port), Err(Failure::NoWorld)));
        assert_eq!(snapshot(&events).phase, Phase::Preparing);
        assert!(!request.canceled());
    }
    request.finish(Ok(()));
    assert_eq!(snapshot(&events).phase, Phase::Idle);
}

#[test]
fn a_slow_helper_can_recover_but_ownership_and_proxy_errors_are_final() {
    let mut misses = Misses::default();
    assert_eq!(misses.helper(Err(Failure::Helper)), Ok(false));
    assert_eq!(misses.helper(Ok(())), Ok(true));
    for error in [
        Failure::Ownership,
        Failure::Lost,
        Failure::GuestProxy,
        Failure::Protocol,
    ] {
        assert_eq!(misses.helper(Err(error)), Err(error));
    }
    assert_eq!(misses.helper(Err(Failure::Helper)), Ok(false));
    assert_eq!(misses.helper(Err(Failure::Helper)), Ok(false));
    assert_eq!(misses.helper(Err(Failure::Helper)), Err(Failure::Helper));
}

#[test]
fn canceled_and_late_observations_cannot_reactivate_a_room() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut first = Attempt::begin(&events, false).unwrap();
    assert!(matches!(Attempt::begin(&events, false), Err(Failure::Busy)));
    stop(&events);
    assert!(first.canceled());
    first.update(|s| s.phase = Phase::Active);
    assert_eq!(snapshot(&events).phase, Phase::Stopping);
    first.cleanup(true);
    first.finish(Err(Failure::Interrupted));
    let view = snapshot(&events);
    assert!(view.cleanup && view.failure.is_none());
    assert_eq!(view.phase, Phase::Idle);
    let mut next = Attempt::begin(&events, false).unwrap();
    first.update(|s| s.phase = Phase::Active);
    first.finish(Err(Failure::Lost));
    assert_eq!(snapshot(&events).phase, Phase::Preparing);
    next.finish(Ok(()));
    assert_eq!(snapshot(&events).phase, Phase::Idle);
}

#[test]
fn shutdown_cancels_the_owner_before_draining() {
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let first = Attempt::begin(&events, false).unwrap();
    let shutdown = lifecycle.begin_shutdown().unwrap();
    drop(first);
    shutdown.join().unwrap();
    assert!(matches!(Attempt::begin(&events, false), Err(Failure::Busy)));
}

#[test]
fn probing_shows_only_results_from_this_attempt_and_preserves_finished_rows() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let probe = Probe {
        node: Node::CATALOG[0],
        latency: Err(ProbeFailure::NonPublic),
        checked: std::time::Instant::now(),
        last_success: None,
    };
    let mut first = Attempt::begin(&events, true).unwrap();
    first.probed(probe);
    assert_eq!(snapshot(&events).phase, Phase::Probing);
    assert_eq!(snapshot(&events).probes[0].latency, probe.latency);
    assert!(matches!(Attempt::begin(&events, true), Err(Failure::Busy)));
    stop(&events);
    first.probed(probe);
    first.finish(Err(Failure::Interrupted));
    let stopped = snapshot(&events);
    assert_eq!(stopped.phase, Phase::Idle);
    assert!(stopped.failure.is_none());
    assert_eq!(stopped.probes.len(), 1);

    let mut next = Attempt::begin(&events, true).unwrap();
    first.probed(probe);
    assert!(snapshot(&events).probes.is_empty());
    let latency = Ok(Duration::from_millis(42));
    next.probed(Probe { latency, ..probe });
    next.finish(Ok(()));
    let finished = snapshot(&events);
    assert_eq!(finished.phase, Phase::Idle);
    assert_eq!(finished.probes[0].latency, latency);
}

#[test]
fn terracotta_invitations_round_trip_with_and_without_a_host_suggestion() {
    let code = "U/YNZE-U61D-2206-HXRG";
    for node in Node::CATALOG.into_iter().map(Some).chain([None]) {
        let active = Active::Terracotta {
            code: code.to_owned(),
            node,
        };
        let text = active.clipboard_text();
        let Invite::Terracotta {
            code: parsed,
            suggestion,
            unknown,
        } = Invite::parse(&text, "").unwrap()
        else {
            panic!("expected a Terracotta invitation");
        };
        assert_eq!(parsed, code);
        assert!(suggestion == node);
        assert!(!unknown);
        assert_eq!(text == code, node.is_none());
    }
}
