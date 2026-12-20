// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_button_follows_the_launch_through_every_phase() {
    assert_eq!(Phase::of(None, false), Phase::Ready);
    assert_eq!(Phase::of(None, true), Phase::Busy);
    assert_eq!(
        Phase::of(Some(&Launch::Installing), false),
        Phase::Installing
    );
    assert_eq!(Phase::of(Some(&Launch::Starting), false), Phase::Starting);
    let running = Launch::Ready { window_shown: true };
    assert_eq!(Phase::of(Some(&running), false), Phase::Running);
    assert_eq!(Phase::of(Some(&Launch::Stopping), false), Phase::Stopping);
    assert_eq!(Phase::of(Some(&Launch::Exited), false), Phase::Ready);
}

#[test]
fn a_failed_attempt_offers_a_retry_once_the_files_are_free() {
    let failed = Launch::Failed("missing files".into());
    assert_eq!(Phase::of(Some(&failed), false), Phase::Retry);
    assert_eq!(Phase::of(Some(&failed), true), Phase::Busy);
}

#[test]
fn only_waiting_phases_disable_the_button() {
    for phase in [Phase::Ready, Phase::Running, Phase::Retry] {
        assert!(!phase.waiting(), "{phase:?}");
    }
    for phase in [
        Phase::Busy,
        Phase::Installing,
        Phase::Starting,
        Phase::Stopping,
    ] {
        assert!(phase.waiting(), "{phase:?}");
    }
}
