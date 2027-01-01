// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::session::Misses;
use super::*;
use crate::desktop::events::DesktopLifecycle;
use std::num::NonZeroU16;

fn guest(code: &str) -> Request {
    Request::Join {
        invite: Invite::parse(code, "").unwrap(),
        player: "Player".to_owned(),
        source: None,
    }
}

#[test]
fn terracotta_join_reports_five_retries_then_the_last_failure() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    let request = guest("U/YNZE-U61D-2206-HXRG");
    let mut phases = Vec::new();
    let mut failures = [
        Failure::HostOffline,
        Failure::Timeout,
        Failure::Unreachable,
        Failure::HostOffline,
        Failure::Timeout,
        Failure::Unreachable,
    ]
    .into_iter();
    let result = events
        .runtime()
        .drive_owner_work(attempt.connect(&request, OPEN_TIMEOUT, || {
            let view = snapshot(&events);
            assert!(view.active.is_none() && view.failure.is_none());
            phases.push(view.phase);
            std::future::ready(Err(failures.next().unwrap()))
        }));
    assert_eq!(result, Err(Failure::Unreachable));
    assert_eq!(
        phases,
        [
            Phase::Opening,
            Phase::Retrying(1),
            Phase::Retrying(2),
            Phase::Retrying(3),
            Phase::Retrying(4),
            Phase::Retrying(5),
        ]
    );
    attempt.finish(result);
    assert_eq!(snapshot(&events).failure, Some(Failure::Unreachable));
}

#[test]
fn a_timed_out_join_releases_its_worker_and_gives_the_next_try_a_fresh_deadline() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    let request = guest("U/YNZE-U61D-2206-HXRG");
    let worker = tokio::sync::Semaphore::new(1);
    let calls = std::cell::Cell::new(0);
    let limit = Duration::from_millis(20);
    let result = events
        .runtime()
        .drive_owner_work(attempt.connect(&request, limit, || async {
            let _lease = worker.try_acquire().unwrap();
            calls.set(calls.get() + 1);
            if calls.get() == 1 {
                std::future::pending::<()>().await;
            }
            Ok(snapshot(&events).phase)
        }));
    assert_eq!(result, Ok(Phase::Retrying(1)));
    assert_eq!(calls.get(), 2);
    assert_eq!(worker.available_permits(), 1);
    attempt.finish(Ok(()));
}

#[test]
fn stopping_during_join_backoff_prevents_the_next_attempt() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    let request = guest("U/YNZE-U61D-2206-HXRG");
    let mut calls = 0;
    let result = events.runtime().drive_owner_work(async {
        let mut connecting = std::pin::pin!(attempt.connect(&request, OPEN_TIMEOUT, || {
            calls += 1;
            std::future::ready(Err(Failure::HostOffline))
        }));
        assert!(futures::poll!(&mut connecting).is_pending());
        assert_eq!(snapshot(&events).phase, Phase::Retrying(1));
        stop(&events);
        connecting.await
    });
    assert_eq!(result, Err(Failure::Interrupted));
    assert_eq!(calls, 1);
    attempt.finish(result);
    assert_eq!(snapshot(&events).phase, Phase::Idle);
    assert!(snapshot(&events).failure.is_none());
}

#[test]
fn stopping_an_in_progress_join_drops_the_worker_before_returning() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    let request = guest("U/YNZE-U61D-2206-HXRG");
    let worker = tokio::sync::Semaphore::new(1);
    let result = events.runtime().drive_owner_work(async {
        let mut connecting = std::pin::pin!(attempt.connect(&request, OPEN_TIMEOUT, || async {
            let _lease = worker.try_acquire().unwrap();
            std::future::pending().await
        }));
        assert!(futures::poll!(&mut connecting).is_pending());
        assert_eq!(worker.available_permits(), 0);
        stop(&events);
        let result = connecting.as_mut().await;
        assert_eq!(worker.available_permits(), 1);
        result
    });
    assert_eq!(result, Err(Failure::Interrupted));
    attempt.finish(result);
    assert_eq!(snapshot(&events).phase, Phase::Idle);
}

#[test]
fn definitive_failures_and_other_room_requests_do_not_retry() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    let terracotta = guest("U/YNZE-U61D-2206-HXRG");
    let sakura = guest("frp-act.com:25565");
    for (request, error) in [
        (&terracotta, Failure::Closed),
        (&terracotta, Failure::Lost),
        (&terracotta, Failure::Invite),
        (&terracotta, Failure::Ownership),
        (&terracotta, Failure::Helper),
        (&terracotta, Failure::GuestProxy),
        (&terracotta, Failure::Protocol),
        (&terracotta, Failure::Interrupted),
        (&sakura, Failure::Unreachable),
        (&Request::Nodes, Failure::Timeout),
    ] {
        let mut calls = 0;
        let result =
            events
                .runtime()
                .drive_owner_work(attempt.connect(request, OPEN_TIMEOUT, || {
                    calls += 1;
                    std::future::ready(Err::<(), _>(error))
                }));
        assert_eq!(result, Err(error));
        assert_eq!(calls, 1);
    }
    attempt.finish(Ok(()));
}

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
        assert!(matches!(
            events.discover_world(port, None),
            Err(Failure::NoWorld)
        ));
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
    let root = tempfile::tempdir().unwrap();
    let data = axlauncher_storage::DataDir::isolated(root.path())
        .unwrap()
        .with_isolated_accounts();
    let accounts = crate::desktop::accounts::for_root(data, &events);
    let shutdown = lifecycle.begin_shutdown().unwrap();
    assert!(first.canceled());
    let access = events.runtime().drive_owner_work(accounts.room_access());
    assert!(matches!(access, Err(Error::Login)));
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
