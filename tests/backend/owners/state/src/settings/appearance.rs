// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const ORIGINAL: &str = r#"{"schema_version":1,"other":7,"data":{"theme":"light","launcher_language":"zh-CN","future":{"kept":true}}}"#;

#[test]
fn system_theme_and_accent_writes_protect_settings_from_a_schema_one_reader() {
    let accent = AccentPreferences {
        rgb: [32, 96, 192],
        atmosphere: true,
    };
    for change in [
        SettingsChange::Theme(ThemeChoice::System),
        SettingsChange::Accent(accent),
    ] {
        let temp = TempRoot::new();
        let paths = DataDir::isolated(temp.path()).unwrap();
        let path = seed(&paths, ORIGINAL);
        let mut data = load_settings(&paths).unwrap().data;
        data.apply_change(change);
        save_settings(&paths, &data).unwrap();
        let written = fs::read(&path).unwrap();
        let document: Value = serde_json::from_slice(&written).unwrap();
        assert_eq!(document["schema_version"], 2);
        assert_eq!(document["other"], 7);
        assert_eq!(document["data"]["future"]["kept"], true);
        assert_eq!(document["data"]["launcher_language"], "zh-CN");
        assert_eq!(load_settings(&paths).unwrap().data, data);
        assert_eq!(fs::read(&path).unwrap(), written);
        update_settings(&paths, |current| {
            current.apply_change(SettingsChange::Theme(ThemeChoice::Light));
            current.apply_change(SettingsChange::Accent(AccentPreferences::default()));
        })
        .unwrap();
        let reset: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(reset["schema_version"], 2);
        assert_eq!(reset["data"]["theme"], "light");
        assert!(reset["data"].get("accent").is_none());
    }
}

#[test]
fn reading_or_aborting_an_appearance_edit_leaves_schema_one_intact() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let path = seed(&paths, ORIGINAL);
    let loaded = load_settings(&paths).unwrap();
    assert_eq!(loaded.origin, SettingsOrigin::Stored);
    assert_eq!(loaded.data.theme(), ThemeChoice::Light);
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    save_settings(&paths, &loaded.data).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    let result = try_update_settings(&paths, |current| {
        current.apply_change(SettingsChange::Theme(ThemeChoice::System));
        Err(SettingsError::ChangedMemory)
    });
    assert!(matches!(result, Err(SettingsError::ChangedMemory)));
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    update_settings(&paths, |current| {
        current.apply_change(SettingsChange::Theme(ThemeChoice::Dark));
    })
    .unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["schema_version"], 1);
    assert_eq!(written["data"]["theme"], "dark");
}

#[test]
fn the_current_schema_does_not_reinterpret_retired_download_keys() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let path = seed(
        &paths,
        r#"{"schema_version":2,"data":{"theme":"system","max_concurrent_downloads":13}}"#,
    );
    let loaded = load_settings(&paths).unwrap();
    assert_eq!(loaded.origin, SettingsOrigin::Stored);
    assert_eq!(loaded.data.theme(), ThemeChoice::System);
    assert_eq!(
        loaded.data.download_limits(),
        SettingsData::default().download_limits()
    );
    update_settings(&paths, |current| {
        current.apply_change(SettingsChange::Doh(false));
    })
    .unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["data"]["max_concurrent_downloads"], 13);
    assert!(written["data"].get("download_connections").is_none());
}

#[test]
fn a_system_theme_saved_in_schema_one_is_protected_on_the_next_write() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let original =
        r#"{"schema_version":1,"data":{"theme":"system","max_concurrent_downloads":13}}"#;
    let path = seed(&paths, original);
    let loaded = load_settings(&paths).unwrap();
    assert_eq!(loaded.data.theme(), ThemeChoice::System);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    update_settings(&paths, |current| {
        current.apply_change(SettingsChange::Doh(false));
    })
    .unwrap();
    let written: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(written["schema_version"], 2);
    assert_eq!(written["data"]["theme"], "system");
    assert_eq!(written["data"]["download_connections"], 13);
    assert!(written["data"].get("max_concurrent_downloads").is_none());
    let data = load_settings(&paths).unwrap().data;
    assert!(!data.use_doh());
    assert_eq!(data.download_limits().0.get(), 13);
}
