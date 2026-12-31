// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_storage::DataDir;

#[test]
fn document_updates_round_trip_through_the_data_root() {
    let directory = tempfile::tempdir().unwrap();
    let root: DataRoot = DataDir::isolated(directory.path()).unwrap().into();
    let design = BannerDesign::new(DyeColor::Purple);
    let state = update(&root, |state| {
        state.record_recent("one".into(), 7, design.clone());
        state.set_export(ExportPreference {
            format: BannerExportFormat::Json,
            version: BannerGameVersion::Modern,
        });
    })
    .unwrap();
    assert_eq!(state.recent.len(), 1);
    assert_eq!(state.recent[0].design, design);
    assert_eq!(load(&root).unwrap(), state);
}

#[test]
fn import_reads_bounded_files_and_export_writes_atomically() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("design.json");
    let design = BannerDesign::new(DyeColor::Green);
    let text = to_design_json(&design);
    save_export(&path, &text).unwrap();
    assert_eq!(read_import(&path).unwrap(), text);
    assert_eq!(
        parse_banner_text(&read_import(&path).unwrap()).unwrap(),
        design
    );

    let large = directory.path().join("large.txt");
    std::fs::write(&large, vec![b'a'; MAX_IMPORT_BYTES + 1]).unwrap();
    assert_eq!(read_import(&large), Err(ImportFileError::TooLarge));
    assert!(matches!(
        read_import(&directory.path().join("missing.json")),
        Err(ImportFileError::Unreadable(_))
    ));
}

#[test]
fn export_replaces_only_the_selected_file_and_reports_commit_failure() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("design.json");
    let neighbor = directory.path().join("design.json.tmp");
    std::fs::write(&neighbor, "keep").unwrap();
    std::fs::write(&destination, "old").unwrap();
    save_export(&destination, "new").unwrap();
    assert_eq!(std::fs::read_to_string(&destination).unwrap(), "new");
    assert_eq!(std::fs::read_to_string(&neighbor).unwrap(), "keep");
    assert!(save_export(directory.path(), "new").is_err());
}

#[test]
fn export_rejects_nonportable_names_and_case_aliases_before_replacing() {
    let directory = tempfile::tempdir().unwrap();
    let save = |name: &str| save_export(&directory.path().join(name), "sample");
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
