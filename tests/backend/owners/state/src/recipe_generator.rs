// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_recipe::{RecipeSlot, RecipeType, SlotValue};
use axlauncher_storage::Document;

fn data_dir() -> (tempfile::TempDir, DataDir) {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    (root, data)
}

#[test]
fn missing_document_loads_the_default_project() {
    let (_root, data) = data_dir();
    let project = load(&data).unwrap();
    assert_eq!(project.version, 2);
    assert_eq!(project.recipes.len(), 1);
}

#[test]
fn first_load_adopts_the_saved_recipe_project_without_rewriting_it() {
    let (root, data) = data_dir();
    let old = root.path().join("settings/recipe-generator.json");
    let current = root.path().join("data/recipe-generator.json");
    let mut project = RecipeProject::default();
    project.recipes[0].group = "existing".into();
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version": 1, "project": project, "other": [3, 5]
    }))
    .unwrap();
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, &bytes).unwrap();
    assert_eq!(load(&data).unwrap(), project);
    assert!(!old.exists());
    assert_eq!(std::fs::read(&current).unwrap(), bytes);
    std::fs::write(&old, b"stale").unwrap();
    assert_eq!(load(&data).unwrap(), project);
    assert_eq!(std::fs::read(old).unwrap(), b"stale");
}

#[test]
fn first_save_adopts_and_protects_a_newer_recipe_document() {
    let (root, data) = data_dir();
    let old = root.path().join("settings/recipe-generator.json");
    let current = root.path().join("data/recipe-generator.json");
    let bytes = br#"{"schema_version":9,"project":{}}"#;
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, bytes).unwrap();
    assert!(matches!(
        save(&data, &RecipeProject::default()),
        Err(RecipeGeneratorError::RefusedSchema { found: 9, .. })
    ));
    assert!(!old.exists());
    assert_eq!(std::fs::read(current).unwrap(), bytes);
}

#[test]
fn failed_recipe_adoption_blocks_both_default_load_and_replacement() {
    let (root, data) = data_dir();
    let old = root.path().join("settings/recipe-generator.json");
    std::fs::create_dir_all(&old).unwrap();
    assert!(matches!(
        load(&data),
        Err(RecipeGeneratorError::Read { .. })
    ));
    assert!(matches!(
        save(&data, &RecipeProject::default()),
        Err(RecipeGeneratorError::Write { .. })
    ));
    assert!(old.is_dir());
    assert!(!data.document(Document::RecipeGenerator).exists());
}

#[test]
fn saved_project_round_trips_through_the_document() {
    let (_root, data) = data_dir();
    let mut project = RecipeProject {
        selected_version: "26.3".to_string(),
        ..RecipeProject::default()
    };
    project.recipes[0].recipe_type = RecipeType::Smelting;
    project.recipes[0].slots.insert(
        RecipeSlot::CookingIngredient,
        SlotValue::Item {
            extra: std::collections::BTreeMap::new(),
            id: "minecraft:beef".to_string(),
            count: None,
        },
    );
    save(&data, &project).unwrap();
    assert_eq!(load(&data).unwrap(), project);
    let raw = std::fs::read_to_string(data.document(Document::RecipeGenerator)).unwrap();
    assert!(raw.contains("\"schema_version\": 1"));
}

#[test]
fn newer_envelope_schemas_are_refused_and_left_untouched() {
    let (_root, data) = data_dir();
    let path = data.document(Document::RecipeGenerator);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let content = r#"{"schema_version": 9, "project": {}}"#;
    std::fs::write(&path, content).unwrap();
    let error = load(&data).unwrap_err();
    assert!(matches!(
        error,
        RecipeGeneratorError::RefusedSchema { found: 9, .. }
    ));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
}

#[test]
fn malformed_documents_report_a_parse_error() {
    let (_root, data) = data_dir();
    let path = data.document(Document::RecipeGenerator);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"not json").unwrap();
    assert!(matches!(
        load(&data).unwrap_err(),
        RecipeGeneratorError::Parse { .. }
    ));
}

#[test]
fn save_refuses_newer_documents_under_the_write_lock() {
    let (_root, data) = data_dir();
    let project = load(&data).unwrap();
    let path = data.document(Document::RecipeGenerator);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for content in [
        r#"{"schema_version":9,"project":{}}"#,
        r#"{"schema_version":1,"project":{"version":42}}"#,
    ] {
        std::fs::write(&path, content).unwrap();
        assert!(load(&data).is_err());
        assert!(save(&data, &project).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    }
}

#[test]
fn save_replaces_a_project_document_it_cannot_decode() {
    let (_root, data) = data_dir();
    let project = load(&data).unwrap();
    let path = data.document(Document::RecipeGenerator);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for content in [r#"{"schema_version":1,"project":{"version":2}}"#, "{"] {
        std::fs::write(&path, content).unwrap();
        assert!(load(&data).is_err());
        save(&data, &project).unwrap();
        assert_eq!(load(&data).unwrap(), project);
    }
}

#[test]
fn non_finite_experience_cannot_corrupt_the_saved_project() {
    let (_root, data) = data_dir();
    let original = RecipeProject::default();
    save(&data, &original).unwrap();
    let mut invalid = original.clone();
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        invalid.recipes[0].cooking.experience = value;
        assert!(save(&data, &invalid).is_err());
        assert_eq!(load(&data).unwrap(), original);
    }
}

#[test]
fn lab_document_limit_is_checked_on_read_and_before_replacement() {
    let (_root, data) = data_dir();
    let project = RecipeProject::default();
    save(&data, &project).unwrap();
    let path = data.document(Document::RecipeGenerator);
    let original = std::fs::read(&path).unwrap();
    let limit = 16 * 1024 * 1024;
    let mut large = project.clone();
    large.recipes[0].group = "A".repeat(limit);
    let result = save(&data, &large);
    assert!(result.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let mut padded = original;
    padded.resize(limit + 1, b' ');
    std::fs::write(&path, &padded).unwrap();
    assert!(matches!(
        load(&data),
        Err(RecipeGeneratorError::Read { .. })
    ));
    save(&data, &project).unwrap();
    assert_eq!(load(&data).unwrap(), project);
}

#[cfg(unix)]
#[test]
fn lab_document_rejects_a_symlink_to_another_valid_document() {
    let (_root, data) = data_dir();
    let project = RecipeProject::default();
    save(&data, &project).unwrap();
    let path = data.document(Document::RecipeGenerator);
    let target = path.with_extension("original");
    std::fs::rename(&path, &target).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert!(matches!(
        load(&data),
        Err(RecipeGeneratorError::Read { .. })
    ));
    assert!(save(&data, &project).is_err());
    assert!(path.is_symlink());
    assert!(target.is_file());
}

#[test]
fn newer_project_versions_are_kept_and_unusable_rows_are_replaced() {
    let (_root, data) = data_dir();
    let path = data.document(Document::RecipeGenerator);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let project = RecipeProject::default();
    let mut newer = serde_json::json!({"schema_version":1,"project":project});
    newer["project"]["version"] = (PROJECT_VERSION + 1).into();
    let original = newer.to_string();
    std::fs::write(&path, &original).unwrap();
    assert!(matches!(
        load(&data),
        Err(RecipeGeneratorError::RefusedSchema { found: v, .. }) if v == PROJECT_VERSION + 1
    ));
    assert!(save(&data, &project).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    for found in [0, 1] {
        let mut older = serde_json::json!({"schema_version":1,"project":project});
        older["project"]["version"] = found.into();
        std::fs::write(&path, older.to_string()).unwrap();
        assert!(
            matches!(load(&data), Err(RecipeGeneratorError::RefusedSchema { found: v, .. }) if v == found)
        );
        save(&data, &project).unwrap();
        assert_eq!(load(&data).unwrap(), project);
    }
    let mut unknown_rows = serde_json::json!({"schema_version":1,"project":project});
    unknown_rows["project"]["recipes"][0]["recipeType"] = "unknown".into();
    std::fs::write(&path, unknown_rows.to_string()).unwrap();
    assert!(matches!(
        load(&data),
        Err(RecipeGeneratorError::Parse { .. })
    ));
    save(&data, &project).unwrap();
    assert_eq!(load(&data).unwrap(), project);
}

#[test]
fn an_empty_recipe_list_is_refused_in_memory_and_replaced_on_disk() {
    let (_root, data) = data_dir();
    let project = RecipeProject::default();
    save(&data, &project).unwrap();
    let mut empty = project.clone();
    empty.recipes.clear();
    assert!(save(&data, &empty).is_err());
    assert_eq!(load(&data).unwrap(), project);
    let path = data.document(Document::RecipeGenerator);
    let content = serde_json::json!({"schema_version": 1, "project": empty}).to_string();
    std::fs::write(&path, &content).unwrap();
    assert!(matches!(
        load(&data),
        Err(RecipeGeneratorError::InvalidProject { .. })
    ));
    save(&data, &project).unwrap();
    assert_eq!(load(&data).unwrap(), project);
}

#[test]
fn recipe_edits_keep_unknown_document_and_project_fields_on_their_own_rows() {
    let (_root, data) = data_dir();
    let mut project = RecipeProject::default();
    project
        .recipes
        .push(axlauncher_recipe::RecipeState::new(RecipeType::Crafting));
    save(&data, &project).unwrap();
    let path = data.document(Document::RecipeGenerator);
    let mut document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    document["other"] = serde_json::json!({"zoom": 3});
    document["project"]["future"] = serde_json::json!(["x", 4]);
    document["project"]["recipes"][0]["source"] = serde_json::json!("first");
    document["project"]["recipes"][0]["cooking"]["scale"] = serde_json::json!(42);
    document["project"]["recipes"][1]["source"] = serde_json::json!("second");
    std::fs::write(&path, document.to_string()).unwrap();
    let mut edited = load(&data).unwrap();
    edited.recipes.swap(0, 1);
    edited.recipes[0].group = "updated".into();
    save(&data, &edited).unwrap();
    let after: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(after["other"], document["other"]);
    assert_eq!(after["project"]["future"], document["project"]["future"]);
    let rows = &after["project"]["recipes"];
    assert_eq!(rows[0]["source"], "second");
    assert_eq!(rows[0]["group"], "updated");
    assert_eq!(rows[1]["source"], "first");
    assert_eq!(rows[1]["cooking"]["scale"], 42);
    edited.recipes.remove(1);
    edited.selected_recipe_id.clone_from(&edited.recipes[0].id);
    save(&data, &edited).unwrap();
    assert_eq!(load(&data).unwrap(), edited);
}

#[test]
fn invalid_recipe_content_is_reported_and_can_be_replaced() {
    let (_root, data) = data_dir();
    let project = RecipeProject::default();
    let mut unknown = project.clone();
    unknown.selected_version = "future".into();
    let mut duplicate = project.clone();
    duplicate.recipes.push(project.recipes[0].clone());
    let mut missing = project.clone();
    missing.selected_recipe_id = "missing".into();
    let path = data.document(Document::RecipeGenerator);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for invalid in [unknown, duplicate, missing] {
        let raw = serde_json::json!({"schema_version":1,"project":invalid}).to_string();
        std::fs::write(&path, &raw).unwrap();
        assert!(matches!(
            load(&data),
            Err(RecipeGeneratorError::InvalidProject { .. })
        ));
        save(&data, &project).unwrap();
        assert_eq!(load(&data).unwrap(), project);
        std::fs::remove_file(&path).unwrap();
        assert!(save(&data, &invalid).is_err());
        assert!(!path.exists());
    }
}

#[test]
fn saving_an_open_recipe_preserves_newer_project_extensions_under_lock() {
    let (_root, data) = data_dir();
    save(&data, &RecipeProject::default()).unwrap();
    let path = data.document(Document::RecipeGenerator);
    let mut original: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    original["project"]["layout"] = serde_json::json!({"zoom": 1});
    std::fs::write(&path, original.to_string()).unwrap();
    let mut open = load(&data).unwrap();
    original["project"]["layout"]["zoom"] = 2.into();
    original["project"]["notes"] = serde_json::json!(["external"]);
    std::fs::write(&path, original.to_string()).unwrap();
    open.recipes[0].group = "local".into();
    save(&data, &open).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["project"]["layout"], original["project"]["layout"]);
    assert_eq!(saved["project"]["notes"], original["project"]["notes"]);
    assert_eq!(saved["project"]["recipes"][0]["group"], "local");
}
