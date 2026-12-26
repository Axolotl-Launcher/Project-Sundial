// SPDX-FileCopyrightText: 2026 Axolotl Team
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
