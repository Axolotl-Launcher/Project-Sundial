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
