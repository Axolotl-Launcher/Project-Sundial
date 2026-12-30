// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn motion_preference_environment_and_direct_commands_commit_once() {
    let fixture = fixture();
    let commit = reply(fixture.service.submit(SettingsRequest::Environment {
        theme: None,
        navigation: None,
        motion_preference: Some(axlauncher_mode::MotionPreference::Standard),
        default_game_language: None,
    }))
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
