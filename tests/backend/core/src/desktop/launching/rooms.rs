// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::events::DesktopLifecycle;

#[test]
fn canceled_and_late_observations_cannot_reactivate_a_room() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut first = Attempt::begin(&events).unwrap();
    assert!(matches!(Attempt::begin(&events), Err(Failure::Busy)));
    stop(&events);
    assert!(first.canceled());
    first.update(|s| s.phase = Phase::Active);
    assert_eq!(snapshot(&events).phase, Phase::Stopping);
    first.cleanup(true);
    first.finish(Err(Failure::Interrupted));
    let view = snapshot(&events);
    assert!(view.cleanup && view.failure.is_none());
    assert_eq!(view.phase, Phase::Idle);
    let mut next = Attempt::begin(&events).unwrap();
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
    let first = Attempt::begin(&events).unwrap();
    let shutdown = lifecycle.begin_shutdown().unwrap();
    drop(first);
    shutdown.join().unwrap();
    assert!(matches!(Attempt::begin(&events), Err(Failure::Busy)));
}
