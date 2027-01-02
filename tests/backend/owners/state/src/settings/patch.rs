// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn accent_defaults_are_sparse_and_invalid_channels_do_not_reset_other_settings() {
    let root = TempRoot::new();
    let paths = DataDir::isolated(root.path()).unwrap();
    let path = seed(
        &paths,
        r#"{"schema_version":1,"data":{"theme":"light","accent":{"rgb":[280,1,2]}}}"#,
    );
    let saved = load_settings(&paths).unwrap();
    assert_eq!(saved.origin, SettingsOrigin::Stored);
    assert_eq!(saved.data.theme(), ThemeChoice::Light);
    assert_eq!(saved.data.accent(), AccentPreferences::default());
    for rgb in [[0, 0, 0], [255, 255, 255], [218, 37, 118]] {
        let choice = AccentPreferences {
            rgb,
            atmosphere: rgb != [218, 37, 118],
        };
        update_settings(&paths, |data| {
            data.apply_change(SettingsChange::Accent(AccentEdit::Rgb(choice.rgb)));
            data.apply_change(SettingsChange::Accent(AccentEdit::Atmosphere(
                choice.atmosphere,
            )));
        })
        .unwrap();
        assert_eq!(load_settings(&paths).unwrap().data.accent(), choice);
    }
    let doc: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(doc.get("accent").is_none());
    assert_eq!(doc["theme"], "light");
}

#[test]
fn accent_edits_keep_unknown_keys_in_the_same_document() {
    let root = TempRoot::new();
    let paths = DataDir::isolated(root.path()).unwrap();
    let path = seed(
        &paths,
        r#"{"schema_version":1,"data":{"accent":{"atmosphere":true,"future":123}}}"#,
    );
    let mut choice = load_settings(&paths).unwrap().data.accent();
    assert!(choice.atmosphere);
    assert_eq!(choice.rgb, [218, 37, 118]);
    choice.rgb = [33, 120, 170];
    update_settings(&paths, |data| {
        data.apply_change(SettingsChange::Accent(AccentEdit::Rgb(choice.rgb)));
    })
    .unwrap();
    let doc: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(doc["accent"]["future"], 123);
    assert_eq!(load_settings(&paths).unwrap().data.accent(), choice);
}

#[test]
fn navigation_defaults_for_existing_settings_and_round_trips_all_choices() {
    let root = TempRoot::new();
    let paths = DataDir::isolated(root.path()).unwrap();
    let path = seed(
        &paths,
        r#"{"schema_version":1,"data":{"theme":"light","future":123}}"#,
    );
    let saved = load_settings(&paths).unwrap().data;
    let mut navigation = saved.navigation();
    assert_eq!(navigation.position, NavigationPosition::Top);
    assert!(navigation.show_labels);
    navigation.position = NavigationPosition::Left;
    navigation.show_labels = false;
    update_settings(&paths, |data| {
        data.apply_change(SettingsChange::Navigation(NavigationEdit::Position(
            navigation.position,
        )));
        data.apply_change(SettingsChange::Navigation(NavigationEdit::ShowLabels(
            navigation.show_labels,
        )));
    })
    .unwrap();
    let saved = load_settings(&paths).unwrap().data;
    assert_eq!(saved.navigation(), navigation);
    assert_eq!(saved.theme(), ThemeChoice::Light);
    let document: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(document["future"], 123);
    assert_eq!(document["navigation"]["position"], "left");
    assert!(document["navigation"].get("separate_row").is_none());
}

#[test]
fn navigation_ignores_the_retired_row_preference_and_keeps_unknown_data() {
    let root = TempRoot::new();
    let paths = DataDir::isolated(root.path()).unwrap();
    let path = seed(
        &paths,
        r#"{"schema_version":1,"data":{"navigation":{"position":"top","separate_row":true,"future":"keep"}}}"#,
    );
    update_settings(&paths, |data| {
        let mut navigation = data.navigation();
        assert_eq!(navigation, NavigationPreferences::default());
        navigation.show_labels = false;
        data.apply_change(SettingsChange::Navigation(NavigationEdit::ShowLabels(
            navigation.show_labels,
        )));
    })
    .unwrap();
    let document: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(document["navigation"]["future"], "keep");
    assert_eq!(document["navigation"]["separate_row"], true);
    let saved = load_settings(&paths).unwrap().data.navigation();
    assert_eq!(saved.position, NavigationPosition::Top);
    assert!(!saved.show_labels);
}

#[test]
fn launcher_language_edits_preserve_the_retired_game_language_as_unknown_data() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let root = &paths;
    let path = seed(
        root,
        r#"{"schema_version":1,"data":{"default_game_language":"ja_jp"}}"#,
    );
    assert_eq!(
        load_settings(root).unwrap().data.launcher_language(),
        LauncherLanguage::English
    );

    update_settings(root, |data| {
        data.apply_change(SettingsChange::LauncherLanguage(
            LauncherLanguage::SimplifiedChinese,
        ));
    })
    .unwrap();

    let data = load_settings(root).unwrap().data;
    assert_eq!(
        data.launcher_language(),
        LauncherLanguage::SimplifiedChinese
    );
    let document: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(document["launcher_language"], "zh-CN");
    assert_eq!(document["default_game_language"], "ja_jp");
}

#[test]
fn an_unrecognized_launcher_language_survives_unrelated_updates() {
    for invalid in [r#""fr-FR""#, "null", "42", r#"{"language": "fr-FR"}"#] {
        let temp = TempRoot::new();
        let paths = DataDir::isolated(temp.path()).unwrap();
        let root = &paths;
        seed(
            root,
            &format!(
                r#"{{"schema_version":1,"data":{{"launcher_language":{invalid},"theme":"light","default_game_language":"ja_jp"}}}}"#
            ),
        );

        let loaded = load_settings(root).unwrap();
        assert_eq!(loaded.origin, SettingsOrigin::Stored);
        assert_eq!(loaded.data.launcher_language(), LauncherLanguage::English);
        assert_eq!(loaded.data.theme(), ThemeChoice::Light);

        let saved = update_settings(root, |data| {
            data.apply_change(SettingsChange::Theme(ThemeChoice::Dark));
        })
        .unwrap();
        assert_eq!(saved.data.theme(), ThemeChoice::Dark);
        let document: Value = serde_json::from_slice(
            &fs::read(root.document(Document::Settings)).expect("read settings"),
        )
        .expect("parse settings");
        assert_eq!(
            document["launcher_language"],
            serde_json::from_str::<Value>(invalid).expect("test value")
        );

        let saved = update_settings(root, |data| {
            data.apply_change(SettingsChange::LauncherLanguage(LauncherLanguage::English));
        })
        .unwrap();
        assert_eq!(saved.data.launcher_language(), LauncherLanguage::English);
        let document: Value = serde_json::from_slice(
            &fs::read(root.document(Document::Settings)).expect("read settings"),
        )
        .expect("parse settings");
        assert!(document.get("launcher_language").is_none());
    }
}

#[test]
fn unused_preferences_survive_edits_without_invalidating_the_document() {
    for (key, value) in [
        ("default_page", Value::Null),
        ("telemetry", Value::from("false")),
        ("default_page", Value::from("instances")),
        ("telemetry", Value::from(true)),
    ] {
        let temp = TempRoot::new();
        let paths = DataDir::isolated(temp.path()).unwrap();
        let document = serde_json::json!({
            "schema_version": 1,
            "data": {
                "launcher_language": "zh-CN",
                "theme": "light",
                "download_connections": 12,
                (key): value,
            }
        });
        let path = seed(&paths, &document.to_string());
        let loaded = load_settings(&paths).unwrap();
        assert_eq!(loaded.origin, SettingsOrigin::Stored, "{key}");
        assert_eq!(loaded.data.theme(), ThemeChoice::Light);

        update_settings(&paths, |data| {
            data.apply_change(SettingsChange::Theme(ThemeChoice::Dark));
        })
        .unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.get(key), Some(&value));
        let reloaded = load_settings(&paths).unwrap().data;
        assert_eq!(reloaded.theme(), ThemeChoice::Dark);
        assert_eq!(
            reloaded.launcher_language(),
            LauncherLanguage::SimplifiedChinese
        );
        assert_eq!(reloaded.download_limits().0.get(), 12);
    }
}

#[test]
fn a_saved_download_limit_survives_renaming_and_other_settings_edits() {
    for (legacy, current, expected) in [(12, None, 12), (0, None, 256), (12, Some(40), 40)] {
        let temp = TempRoot::new();
        let paths = DataDir::isolated(temp.path()).unwrap();
        let mut old = serde_json::json!({
            "schema_version": 1,
            "data": {"max_concurrent_downloads": legacy, "theme": "dark"}
        });
        if let Some(limit) = current {
            old["data"]["download_connections"] = limit.into();
        }
        let path = seed(&paths, &old.to_string());
        assert_eq!(
            load_settings(&paths)
                .unwrap()
                .data
                .download_limits()
                .0
                .get(),
            expected
        );
        update_settings(&paths, |data| {
            data.apply_change(SettingsChange::Theme(ThemeChoice::Light));
        })
        .unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert!(saved.get("max_concurrent_downloads").is_none());
        assert_eq!(
            load_settings(&paths)
                .unwrap()
                .data
                .download_limits()
                .0
                .get(),
            expected
        );
    }
}

#[test]
fn a_deferred_language_stays_on_disk_without_changing_the_interface() {
    let temp = TempRoot::new();
    let data = DataDir::isolated(temp.path()).unwrap();
    let path = seed(
        &data,
        r#"{"schema_version":1,"data":{"launcher_language":"zh-TW"}}"#,
    );
    let loaded = load_settings(&data).unwrap();
    assert_eq!(loaded.data.launcher_language(), LauncherLanguage::English);
    update_settings(&data, |settings| {
        settings.apply_change(SettingsChange::LauncherLanguage(
            LauncherLanguage::SimplifiedChinese,
        ));
    })
    .unwrap();
    let document: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(document["launcher_language"], "zh-CN");
}

#[test]
fn existing_screenshot_groups_survive_unrelated_settings_edits() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let path = seed(
        &paths,
        r#"{"schema_version":1,"data":{"screenshot_groups":{"Trips":["Alpha/Frame.png"]}}}"#,
    );
    update_settings(&paths, |settings| {
        settings.apply_change(SettingsChange::Theme(ThemeChoice::Light));
    })
    .unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(
        saved["screenshot_groups"],
        serde_json::json!({"Trips": ["Alpha/Frame.png"]})
    );
}
