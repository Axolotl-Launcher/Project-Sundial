// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::events::DesktopLifecycle;

#[test]
fn a_room_recovers_after_sporadic_misses_and_stops_after_three_in_a_row() {
    let mut misses = Misses::default();
    let mut view = Snapshot::default();
    assert_eq!(misses.observe(false, Failure::Lost), Ok(false));
    refreshed(&mut view, None);
    assert_eq!(view.phase, Phase::Degraded);
    assert_eq!(misses.observe(true, Failure::Lost), Ok(true));
    refreshed(
        &mut view,
        Some(GameStatus {
            version: "test".into(),
            protocol: 1,
            players: None,
        }),
    );
    assert_eq!(view.phase, Phase::Active);
    assert_eq!(misses.observe(false, Failure::Lost), Ok(false));
    assert_eq!(misses.observe(false, Failure::Lost), Ok(false));
    assert_eq!(misses.observe(false, Failure::Lost), Err(Failure::Lost));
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
