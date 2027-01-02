// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
        data.apply_change(SettingsChange::Navigation(navigation));
    })
    .unwrap();
    let saved = load_settings(&paths).unwrap().data;
    assert_eq!(saved.navigation(), navigation);
    assert_eq!(saved.theme(), ThemeChoice::Light);
    let document: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(document["data"]["future"], 123);
    assert_eq!(document["data"]["navigation"]["position"], "left");
    assert!(document["data"]["navigation"].get("separate_row").is_none());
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
        data.apply_change(SettingsChange::Navigation(navigation));
    })
    .unwrap();
    let document: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(document["data"]["navigation"]["future"], "keep");
    assert_eq!(document["data"]["navigation"]["separate_row"], true);
    let saved = load_settings(&paths).unwrap().data.navigation();
    assert_eq!(saved.position, NavigationPosition::Top);
    assert!(!saved.show_labels);
}

#[test]
fn an_unrecognized_navigation_position_survives_saves_until_replaced() {
    for invalid in [r#""right""#, "42", "null"] {
        let root = TempRoot::new();
        let paths = DataDir::isolated(root.path()).unwrap();
        let path = seed(
            &paths,
            &format!(
                r#"{{"schema_version":1,"data":{{"navigation":{{"position":{invalid},"show_labels":false,"future":"keep"}}}}}}"#
            ),
        );
        let navigation = load_settings(&paths).unwrap().data.navigation();
        assert_eq!(navigation.position, NavigationPosition::Top, "{invalid}");
        assert!(!navigation.show_labels, "{invalid}");

        update_settings(&paths, |data| {
            data.apply_change(SettingsChange::Theme(ThemeChoice::Light));
            let mut navigation = data.navigation();
            navigation.show_labels = true;
            data.apply_change(SettingsChange::Navigation(navigation));
        })
        .unwrap();
        let document: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            document["data"]["navigation"]["position"],
            serde_json::from_str::<Value>(invalid).unwrap(),
            "{invalid}"
        );
        assert_eq!(document["data"]["navigation"]["show_labels"], true);
        assert_eq!(document["data"]["navigation"]["future"], "keep");

        update_settings(&paths, |data| {
            let mut navigation = data.navigation();
            navigation.position = NavigationPosition::Left;
            data.apply_change(SettingsChange::Navigation(navigation));
        })
        .unwrap();
        let document: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(document["data"]["navigation"]["position"], "left");
        assert_eq!(document["data"]["navigation"]["future"], "keep");
        assert_eq!(
            load_settings(&paths).unwrap().data.navigation().position,
            NavigationPosition::Left
        );
    }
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
    assert_eq!(data.extra["default_game_language"], "ja_jp");
    let document: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(document["data"]["launcher_language"], "zh-CN");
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
        assert_eq!(loaded.data.extra["default_game_language"], "ja_jp");

        let saved = update_settings(root, |data| {
            data.apply_change(SettingsChange::Theme(ThemeChoice::Dark));
        })
        .unwrap();
        assert_eq!(saved.data.theme(), ThemeChoice::Dark);
        assert_eq!(saved.data.extra["default_game_language"], "ja_jp");
        let document: Value = serde_json::from_slice(
            &fs::read(root.document(Document::Settings)).expect("read settings"),
        )
        .expect("parse settings");
        assert_eq!(
            document["data"]["launcher_language"],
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
        assert_eq!(document["data"]["launcher_language"], "en-US");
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
        assert_eq!(saved["data"].get(key), Some(&value));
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
        assert!(saved["data"].get("max_concurrent_downloads").is_none());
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
    assert_eq!(document["data"]["launcher_language"], "zh-CN");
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
        saved["data"]["screenshot_groups"],
        serde_json::json!({"Trips": ["Alpha/Frame.png"]})
    );
}
