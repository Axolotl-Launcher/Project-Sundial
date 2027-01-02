// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_recipe::{RecipeState, RecipeType};
use axlauncher_storage::DataDir;

fn data_root(directory: &tempfile::TempDir) -> Result<DataRoot, String> {
    DataDir::isolated(directory.path())
        .map(Into::into)
        .map_err(|error| error.to_string())
}

#[test]
fn project_round_trips_through_the_desktop_facade() -> Result<(), String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let root = data_root(&directory)?;
    let mut project = load(&root).map_err(|error| error.to_string())?;
    project.recipes.push(RecipeState::new(RecipeType::Smelting));
    save(&root, &project).map_err(|error| error.to_string())?;
    let loaded = load(&root).map_err(|error| error.to_string())?;
    assert_eq!(loaded, project);
    Ok(())
}

#[test]
fn export_replaces_only_the_selected_file_and_reports_commit_failure() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("design.json");
    let neighbor = directory.path().join("design.json.tmp");
    std::fs::write(&neighbor, "keep").unwrap();
    std::fs::write(&destination, "old").unwrap();
    save_export(&destination, b"new").unwrap();
    assert_eq!(std::fs::read_to_string(&destination).unwrap(), "new");
    assert_eq!(std::fs::read_to_string(&neighbor).unwrap(), "keep");
    assert!(save_export(directory.path(), b"new").is_err());
}

#[test]
fn export_rejects_nonportable_names_and_case_aliases_before_replacing() {
    let directory = tempfile::tempdir().unwrap();
    let save = |name: &str| save_export(&directory.path().join(name), b"sample");
    for name in [
        "NUL.json",
        "aux.txt",
        "COM9.zip",
        "data.",
        "data ",
        "name:stream",
    ] {
        assert!(save(name).is_err(), "{name}");
    }
    assert!(save(&"木".repeat(86)).is_err());
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    let existing = directory.path().join("Design.json");
    std::fs::write(&existing, "keep").unwrap();
    assert!(save("design.json").is_err());
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep");
    save("Design.json").unwrap();
    assert_eq!(std::fs::read(&existing).unwrap(), b"sample");
    save("设计.json").unwrap();
}
