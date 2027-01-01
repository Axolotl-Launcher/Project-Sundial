// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn unknown_motion_preference_falls_back_to_follow_system() {
    for invalid in [r#""cinema""#, "null", "42", r#"{"mode": "standard"}"#] {
        let temp = TempRoot::new();
        let paths = DataDir::isolated(temp.path()).unwrap();
        seed(
            &paths,
            &format!(
                r#"{{"schema_version":1,"data":{{"motion_preference":{invalid},"theme":"light","default_game_language":"ja_jp"}}}}"#
            ),
        );
        let loaded = load_settings(&paths).expect("load");
        assert_eq!(loaded.origin, SettingsOrigin::Stored);
        assert_eq!(loaded.data.motion_preference(), MotionPreference::System);
        assert_eq!(loaded.data.theme(), ThemeChoice::Light);
        assert_eq!(loaded.data.extra["default_game_language"], "ja_jp");
    }
}

#[test]
fn motion_preference_roundtrips_reduced_standard_and_system() {
    for preference in [
        MotionPreference::Reduced,
        MotionPreference::Standard,
        MotionPreference::System,
    ] {
        let temp = TempRoot::new();
        let paths = DataDir::isolated(temp.path()).unwrap();
        let mut data = SettingsData::default();
        assert_eq!(data.motion_preference(), MotionPreference::System);
        data.apply_change(SettingsChange::MotionPreference(preference));
        save_settings(&paths, &data).expect("save");
        let loaded = load_settings(&paths).expect("load");
        assert_eq!(loaded.data.motion_preference(), preference);
    }
}

#[test]
fn motion_preference_defaults_when_absent_and_survives_unrelated_updates() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    seed(
        &paths,
        r#"{"schema_version":1,"data":{"theme":"light","default_game_language":"ja_jp"}}"#,
    );
    assert_eq!(
        load_settings(&paths).unwrap().data.motion_preference(),
        MotionPreference::System
    );
    let saved = update_settings(&paths, |data| {
        data.apply_change(SettingsChange::MotionPreference(MotionPreference::Reduced));
    })
    .unwrap();
    assert_eq!(saved.data.motion_preference(), MotionPreference::Reduced);
    update_settings(&paths, |data| {
        data.apply_change(SettingsChange::Theme(ThemeChoice::Dark));
    })
    .unwrap();
    let loaded = load_settings(&paths).unwrap().data;
    assert_eq!(loaded.motion_preference(), MotionPreference::Reduced);
    assert_eq!(loaded.theme(), ThemeChoice::Dark);
    assert_eq!(loaded.extra["default_game_language"], "ja_jp");
}
