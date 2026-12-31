// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::test_support::TempRoot;
use axlauncher_banner::{BannerDesign, BannerLayer, BannerPattern, DyeColor};

fn design(color: DyeColor) -> BannerDesign {
    BannerDesign {
        base_color: color,
        layers: vec![BannerLayer {
            pattern: BannerPattern::Border,
            color: DyeColor::White,
        }],
    }
}

#[test]
fn recent_designs_deduplicate_move_first_and_stay_bounded() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path()).unwrap();
    assert_eq!(load(&data).unwrap(), BannerDesignerState::default());
    let (_, state) = update(&data, |state| {
        for (index, color) in DyeColor::ALL.into_iter().enumerate() {
            state.record_recent(format!("banner-{index}"), index as u64, design(color));
        }
    })
    .unwrap();
    assert_eq!(state.recent.len(), RECENT_LIMIT);
    assert_eq!(state.recent[0].design.base_color, DyeColor::Black);
    let (_, state) = update(&data, |state| {
        state.record_recent("again".into(), 99, design(DyeColor::Black));
    })
    .unwrap();
    assert_eq!(state.recent.len(), RECENT_LIMIT);
    assert_eq!(state.recent[0].id, "again");
    assert_eq!(
        state
            .recent
            .iter()
            .filter(|record| record.design.base_color == DyeColor::Black)
            .count(),
        1
    );
    let (_, state) = update(&data, |state| state.remove_recent("again")).unwrap();
    assert!(state.recent.iter().all(|record| record.id != "again"));
    let (_, state) = update(&data, BannerDesignerState::clear_recent).unwrap();
    assert!(state.recent.is_empty());
    assert_eq!(load(&data).unwrap(), state);
}

#[test]
fn export_preference_and_layers_are_normalized_and_schema_is_checked() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path()).unwrap();
    let preference = ExportPreference {
        format: BannerExportFormat::Data,
        version: BannerGameVersion::ItemNbt,
    };
    let (_, state) = update(&data, |state| {
        state.set_export(preference);
        state.record_recent(
            "too-many".into(),
            1,
            BannerDesign {
                base_color: DyeColor::Red,
                layers: vec![
                    BannerLayer {
                        pattern: BannerPattern::Border,
                        color: DyeColor::White
                    };
                    9
                ],
            },
        );
    })
    .unwrap();
    assert_eq!(state.export, Some(preference));
    assert_eq!(state.recent[0].design.layers.len(), 6);
    assert_eq!(load(&data).unwrap(), state);

    std::fs::write(
        data.document(Document::BannerDesigner),
        r#"{"schema_version":9,"recent":[]}"#,
    )
    .unwrap();
    assert!(matches!(
        load(&data),
        Err(BannerDesignerError::RefusedSchema { found: 9, .. })
    ));
}

#[test]
fn lab_document_limit_is_checked_on_read_and_before_replacement() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path()).unwrap();
    update(&data, |state| state.clear_recent()).unwrap();
    let path = data.document(Document::BannerDesigner);
    let original = std::fs::read(&path).unwrap();
    let limit = 16 * 1024 * 1024;
    let result = update(&data, |state| {
        state.record_recent("A".repeat(limit), 1, design(DyeColor::Red));
    });
    assert!(result.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let mut padded = original;
    padded.resize(limit + 1, b' ');
    std::fs::write(&path, &padded).unwrap();
    assert!(matches!(load(&data), Err(BannerDesignerError::Read { .. })));
    assert!(update(&data, BannerDesignerState::clear_recent).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), padded);
}

#[cfg(unix)]
#[test]
fn lab_document_rejects_a_symlink_to_another_valid_document() {
    let root = TempRoot::new();
    let data = DataDir::isolated(root.path()).unwrap();
    update(&data, |state| state.clear_recent()).unwrap();
    let path = data.document(Document::BannerDesigner);
    let target = path.with_extension("original");
    std::fs::rename(&path, &target).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert!(matches!(load(&data), Err(BannerDesignerError::Read { .. })));
    assert!(update(&data, BannerDesignerState::clear_recent).is_err());
    assert!(path.is_symlink());
    assert!(target.is_file());
}
