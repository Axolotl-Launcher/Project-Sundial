// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_launcher_language_defaults_and_persists_independently_of_minecraft() {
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
    assert_eq!(data.default_game_language(), "ja_jp");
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
        assert_eq!(loaded.data.default_game_language(), "ja_jp");

        let saved = update_settings(root, |data| {
            data.apply_change(SettingsChange::Theme(ThemeChoice::Dark));
        })
        .unwrap();
        assert_eq!(saved.data.theme(), ThemeChoice::Dark);
        assert_eq!(saved.data.default_game_language(), "ja_jp");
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
fn screenshot_group_rename_preserves_existing_destinations_and_members() {
    use ScreenshotGroupEdit as Edit;
    let mut settings = SettingsData::default();
    for name in ["one", "two"] {
        settings
            .edit_screenshot_group(Edit::Create(
                name.to_owned(),
                [format!("{name}/Frame.png")].into(),
            ))
            .unwrap();
    }
    let before = settings.clone();
    for edit in [
        Edit::Create("two".into(), ["unexpected".into()].into()),
        Edit::Add("gone".into(), ["unexpected".into()].into()),
        Edit::Remove("gone".into(), std::collections::BTreeSet::new()),
        Edit::Delete("gone".into()),
        Edit::Rename {
            from: "gone".into(),
            to: "three".into(),
        },
        Edit::Rename {
            from: "one".into(),
            to: "two".into(),
        },
    ] {
        assert!(settings.edit_screenshot_group(edit).is_none());
        assert_eq!(settings, before);
    }
    settings
        .edit_screenshot_group(Edit::Rename {
            from: "one".into(),
            to: "three".into(),
        })
        .unwrap();
    assert_eq!(
        settings.screenshot_group_names().collect::<Vec<_>>(),
        ["three", "two"]
    );
    assert!(
        settings
            .screenshot_members("two")
            .unwrap()
            .contains("two/Frame.png")
    );
    assert!(
        settings
            .screenshot_members("three")
            .unwrap()
            .contains("one/Frame.png")
    );
}

#[test]
fn traditional_chinese_round_trips_through_launcher_settings() {
    let temp = TempRoot::new();
    let data = DataDir::isolated(temp.path()).unwrap();
    let path = seed(&data, r#"{"schema_version":1,"data":{}}"#);
    update_settings(&data, |settings| {
        settings.apply_change(SettingsChange::LauncherLanguage(
            LauncherLanguage::TraditionalChinese,
        ));
    })
    .unwrap();
    let document: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(document["data"]["launcher_language"], "zh-TW");
    assert_eq!(
        load_settings(&data).unwrap().data.launcher_language(),
        LauncherLanguage::TraditionalChinese
    );
}

#[test]
fn invalid_screenshot_groups_leave_persisted_settings_unchanged() {
    use ScreenshotGroupEdit as Edit;
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let save = |edit| {
        try_update_settings(&paths, |settings| {
            settings
                .edit_screenshot_group(edit)
                .ok_or(SettingsError::InvalidScreenshotGroup)
        })
    };
    save(Edit::Create("one".into(), ["Frame.png".into()].into())).unwrap();
    let before = load_settings(&paths).unwrap().data;
    for name in ["", " ", " a", "a\nb", &"a".repeat(65), "one"] {
        let result = save(Edit::Create(name.into(), std::collections::BTreeSet::new()));
        assert!(matches!(result, Err(SettingsError::InvalidScreenshotGroup)));
        assert_eq!(load_settings(&paths).unwrap().data, before);
    }
}
