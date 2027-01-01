// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_button_follows_the_launch_through_every_phase() {
    assert_eq!(Phase::of(None, None), Phase::Ready);
    assert_eq!(
        Phase::of(None, Some(LaunchBlock::MissingVersion)),
        Phase::MissingVersion
    );
    assert_eq!(Phase::of(None, Some(LaunchBlock::Busy)), Phase::Busy);
    assert_eq!(
        Phase::of(Some(&Launch::Installing), None),
        Phase::Installing
    );
    assert_eq!(Phase::of(Some(&Launch::Starting), None), Phase::Starting);
    let running = Launch::Ready { window_shown: true };
    assert_eq!(Phase::of(Some(&running), None), Phase::Running);
    assert_eq!(Phase::of(Some(&Launch::Stopping), None), Phase::Stopping);
    assert_eq!(Phase::of(Some(&Launch::Exited), None), Phase::Ready);
}

#[test]
fn a_failed_attempt_offers_a_retry_once_the_files_are_free() {
    let failed = Launch::Failed("missing files".into());
    assert_eq!(Phase::of(Some(&failed), None), Phase::Retry);
    assert_eq!(
        Phase::of(Some(&failed), Some(LaunchBlock::Busy)),
        Phase::Busy
    );
}

#[test]
fn only_waiting_phases_animate() {
    for phase in [
        Phase::Ready,
        Phase::Running,
        Phase::Retry,
        Phase::MissingVersion,
    ] {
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
