// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn unchanged_navigation_publishes_only_an_unchanged_terminal() {
    let fixture = fixture();
    reply(
        fixture
            .service
            .submit(SettingsRequest::Theme(ThemeChoice::Light)),
    )
    .unwrap();
    fixture.committed();
    fixture.settled();
    let unchanged = reply(
        fixture
            .service
            .submit(SettingsRequest::Navigation(NavigationPreferences::default())),
    )
    .unwrap();
    assert!(unchanged.is_none());
    assert_unversioned_terminal(&fixture, SettingsOutcome::Unchanged);
}

#[test]
fn motion_preferences_commit_once_per_change() {
    let fixture = fixture();
    let commit = reply(fixture.service.submit(SettingsRequest::MotionPreference(
        axlauncher_mode::MotionPreference::Standard,
    )))
    .unwrap()
    .unwrap();
    assert_eq!(
        commit.payload().snapshot().motion_preference(),
        axlauncher_mode::MotionPreference::Standard
    );
    fixture.committed();
    fixture.settled();

    let commit = reply(fixture.service.submit(SettingsRequest::MotionPreference(
        axlauncher_mode::MotionPreference::Reduced,
    )))
    .unwrap()
    .unwrap();
    assert_eq!(
        commit.payload().snapshot().motion_preference(),
        axlauncher_mode::MotionPreference::Reduced
    );
    fixture.committed();
    fixture.settled();
    assert_eq!(
        SettingsClient::load(&fixture.data)
            .unwrap()
            .motion_preference(),
        axlauncher_mode::MotionPreference::Reduced
    );
}
