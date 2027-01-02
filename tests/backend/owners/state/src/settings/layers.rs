// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::test_support::TempRoot;
use serde_json::json;

fn configure(paths: &DataDir, config: &str) -> PathBuf {
    let path = paths.document(Document::SettingsConfig);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, config).unwrap();
    path
}

fn local(paths: &DataDir) -> Value {
    serde_json::from_slice(&fs::read(paths.document(Document::Settings)).unwrap()).unwrap()
}

fn apply(paths: &DataDir, change: SettingsChange) -> SettingsWrite {
    update_settings(paths, |settings| {
        settings.apply_change(change);
    })
    .unwrap()
}

#[test]
fn gui_stores_only_the_difference_from_the_current_handwritten_config() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let original = r#"{ "theme": "light", "use_doh": false, "future": [1] }"#;
    let config = configure(&paths, original);
    let initial = load_settings(&paths).unwrap().data;
    assert_eq!(initial.theme(), ThemeChoice::Light);
    assert!(!initial.use_doh());
    assert_eq!(local(&paths), json!({}));
    let saved = apply(&paths, SettingsChange::Theme(ThemeChoice::Dark));
    assert_eq!(local(&paths), json!({"theme":"dark"}));
    assert_eq!(load_settings(&paths).unwrap().data, saved.data);
    assert!(!apply(&paths, SettingsChange::Theme(ThemeChoice::Dark)).changed);
    apply(&paths, SettingsChange::Theme(ThemeChoice::Light));
    assert_eq!(local(&paths), json!({}));
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
    fs::write(config, r#"{"theme":"system"}"#).unwrap();
    let next = load_settings(&paths).unwrap().data;
    assert_eq!(next.theme(), ThemeChoice::System);
    assert!(next.use_doh());
}

#[test]
fn invalid_values_do_not_poison_neighbors_and_survive_unrelated_writes() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let mut raw = json!({
        "theme":"future", "memory":{"mode":"future"}, "motion_preference":7,
        "launcher_language":null, "favorite_instances":[true], "use_doh":"true",
        "minecraft_metadata_source":[], "minecraft_file_source":false,
        "content_file_source":"future", "maven_central_source":1,
        "download_connections":0, "download_speed_limit":-1,
        "home":{"challenge":"1", "widgets":[], "other":7},
        "accent":{"rgb":[256,0,0],"atmosphere":true},
        "navigation":{"position":"bottom","show_labels":false,"future":null},
        "data":{"theme":"light"}, "unknown":{"keep":true}
    });
    seed(&paths, &raw.to_string());
    let loaded = load_settings(&paths).unwrap();
    assert_eq!(loaded.origin, SettingsOrigin::Stored);
    let data = loaded.data;
    assert_eq!(data.theme(), ThemeChoice::Dark);
    assert_eq!(data.memory(), MemoryAllocation::Automatic);
    assert_eq!(data.motion_preference(), MotionPreference::System);
    assert_eq!(data.launcher_language(), LauncherLanguage::English);
    assert!(!data.is_favorite("true"));
    assert!(data.use_doh());
    assert_eq!(
        data.download_limits(),
        SettingsData::default().download_limits()
    );
    for source in [
        DownloadSource::MinecraftMetadata,
        DownloadSource::MinecraftFiles,
        DownloadSource::MavenCentral,
        DownloadSource::ContentFiles,
    ] {
        assert_eq!(data.download_source(source), SourcePreference::Auto);
    }
    assert!(data.home().widgets.is_empty());
    assert_eq!(data.home().challenge, 0);
    assert!(data.accent().atmosphere);
    assert_eq!(data.accent().rgb, AccentPreferences::default().rgb);
    assert_eq!(data.navigation().position, NavigationPosition::Top);
    assert!(!data.navigation().show_labels);
    apply(&paths, SettingsChange::FallenProxy(true));
    raw["use_fallen_proxy"] = true.into();
    assert_eq!(local(&paths), raw);
    apply(
        &paths,
        SettingsChange::Navigation(NavigationEdit::ShowLabels(true)),
    );
    raw["navigation"]
        .as_object_mut()
        .unwrap()
        .remove("show_labels");
    assert_eq!(local(&paths), raw);
    assert!(apply(&paths, SettingsChange::Theme(ThemeChoice::Dark)).changed);
    raw.as_object_mut().unwrap().remove("theme");
    assert_eq!(local(&paths), raw);
}

#[test]
fn nested_preferences_inherit_independently_and_unlimited_can_override_a_limit() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    configure(
        &paths,
        r#"{"accent":{"rgb":[1,2,3]},"download_speed_limit":123,"theme":"system"}"#,
    );
    seed(
        &paths,
        r#"{"theme":"bad","download_speed_limit":0,"accent":{"atmosphere":true,"future":9}}"#,
    );
    let data = load_settings(&paths).unwrap().data;
    assert_eq!(data.theme(), ThemeChoice::System);
    assert_eq!(
        data.accent(),
        AccentPreferences {
            rgb: [1, 2, 3],
            atmosphere: true
        }
    );
    assert_eq!(data.download_limits().1.unwrap().get(), 123);
    apply(&paths, SettingsChange::DownloadSpeedLimit(None));
    assert_eq!(
        load_settings(&paths).unwrap().data.download_limits().1,
        None
    );
    assert_eq!(
        local(&paths).get("download_speed_limit"),
        Some(&Value::Null)
    );
    apply(
        &paths,
        SettingsChange::DownloadSpeedLimit(data.download_limits().1),
    );
    apply(
        &paths,
        SettingsChange::Accent(AccentEdit::Atmosphere(false)),
    );
    assert_eq!(local(&paths), json!({"theme":"bad","accent":{"future":9}}));
}

#[test]
fn old_generated_defaults_do_not_pin_settings_and_migration_is_idempotent() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    configure(
        &paths,
        r#"{"theme":"light","navigation":{"position":"left"}}"#,
    );
    let original = r#"{"schema_version":2,"data":{"theme":"dark","navigation":{"position":"top","show_labels":false},"use_doh":true,"download_connections":256,"future":2}}"#;
    let path = seed(&paths, original);
    let data = load_settings(&paths).unwrap().data;
    assert_eq!(data.theme(), ThemeChoice::Light);
    assert_eq!(data.navigation().position, NavigationPosition::Left);
    assert!(!data.navigation().show_labels);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    apply(&paths, SettingsChange::FallenProxy(true));
    let expected = json!({"future":2,"navigation":{"show_labels":false},"use_fallen_proxy":true});
    assert_eq!(local(&paths), expected);
    assert!(!apply(&paths, SettingsChange::FallenProxy(true)).changed);
    assert_eq!(local(&paths), expected);
}

#[test]
fn a_damaged_local_document_recovers_the_handwritten_layer() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    configure(&paths, r#"{"theme":"light"}"#);
    for invalid in ["null", "[]", "{bad"] {
        seed(&paths, invalid);
        let loaded = load_settings(&paths).unwrap();
        let SettingsOrigin::Quarantined { path } = loaded.origin else {
            panic!()
        };
        assert_eq!(fs::read_to_string(path).unwrap(), invalid);
        assert_eq!(loaded.data.theme(), ThemeChoice::Light);
        assert_eq!(local(&paths), json!({}));
    }
}

#[test]
fn malformed_handwritten_config_blocks_edits_without_replacing_either_file() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let path = configure(&paths, "{");
    let original = r#"{"theme":"light"}"#;
    let gui = seed(&paths, original);
    assert!(matches!(
        load_settings(&paths),
        Err(SettingsError::RefusedUnreadable { .. })
    ));
    assert!(save_settings(&paths, &SettingsData::default()).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "{");
    assert_eq!(fs::read_to_string(gui).unwrap(), original);
}

#[test]
fn a_speed_edit_preserves_the_unmodified_invalid_half() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    seed(
        &paths,
        r#"{"download_connections":0,"download_speed_limit":"auto"}"#,
    );
    let speed = std::num::NonZeroU64::new(8192);
    update_settings(&paths, |data| {
        data.apply_change(SettingsChange::DownloadSpeedLimit(speed));
    })
    .unwrap();
    assert_eq!(
        local(&paths),
        json!({"download_connections":0,"download_speed_limit":8192})
    );
    assert_eq!(
        load_settings(&paths).unwrap().data.download_limits().1,
        speed
    );
}

#[test]
fn explicit_limit_resets_clear_only_the_selected_invalid_override() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    configure(&paths, r#"{"download_connections":42}"#);
    seed(
        &paths,
        r#"{"download_connections":0,"download_speed_limit":"auto"}"#,
    );
    let (count, speed) = load_settings(&paths).unwrap().data.download_limits();
    assert!(apply(&paths, SettingsChange::DownloadConnections(count)).changed);
    assert_eq!(local(&paths), json!({"download_speed_limit":"auto"}));
    assert!(apply(&paths, SettingsChange::DownloadSpeedLimit(speed)).changed);
    assert_eq!(local(&paths), json!({}));
    assert!(!apply(&paths, SettingsChange::DownloadSpeedLimit(speed)).changed);
}

#[test]
fn local_migration_retires_only_reserved_schema_metadata() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    let original =
        r#"{"schema":"old","$schema":"editor","schema_version":2,"future":{"schema":3}}"#;
    let config = configure(&paths, original);
    let gui = seed(&paths, original);
    load_settings(&paths).unwrap();
    assert_eq!(fs::read_to_string(gui).unwrap(), original);
    apply(&paths, SettingsChange::Doh(false));
    assert_eq!(
        local(&paths),
        json!({"future":{"schema":3},"use_doh":false})
    );
    assert_eq!(fs::read_to_string(config).unwrap(), original);
}

#[test]
fn explicit_group_edits_remove_only_the_targeted_invalid_leaf() {
    let temp = TempRoot::new();
    let paths = DataDir::isolated(temp.path()).unwrap();
    configure(
        &paths,
        r#"{"navigation":{"position":"left"},"accent":{"rgb":[1,2,3]}}"#,
    );
    seed(
        &paths,
        r#"{"accent":{"rgb":false,"atmosphere":3},"navigation":{"position":"bottom","show_labels":0},"home":{"challenge":"bad","widgets":true}}"#,
    );
    let initial = load_settings(&paths).unwrap().data;
    let edits = [
        SettingsChange::Home(HomeEdit::Challenge(initial.home().challenge)),
        SettingsChange::Navigation(NavigationEdit::Position(initial.navigation().position)),
        SettingsChange::Accent(AccentEdit::Rgb(initial.accent().rgb)),
    ];
    for edit in edits {
        let saved = apply(&paths, edit.clone());
        assert!(saved.changed);
        assert_eq!(saved.data, load_settings(&paths).unwrap().data);
        assert!(!apply(&paths, edit).changed);
    }
    assert_eq!(
        local(&paths),
        json!({"accent":{"atmosphere":3},"navigation":{"show_labels":0},"home":{"widgets":true}})
    );
}
