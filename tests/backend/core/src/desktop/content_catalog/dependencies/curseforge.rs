// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::content_catalog::Provider;
use crate::desktop::curseforge::{File, FileDependency};

fn file(dependencies: Vec<FileDependency>) -> File {
    File {
        id: 5_000_001,
        mod_id: 238_222,
        game_id: 432,
        display_name: "Example 1.0".into(),
        file_name: "example-1.0.jar".into(),
        file_length: 3,
        download_url: None,
        is_available: true,
        game_versions: vec!["1.21.1".into(), "NeoForge".into()],
        file_date: Some("2026-02-01T00:00:00Z".into()),
        file_fingerprint: None,
        release_type: None,
        download_count: None,
        is_server_pack: None,
        server_pack_file_id: None,
        sortable_game_versions: Vec::new(),
        dependencies,
        hashes: Vec::new(),
    }
}

fn relation(mod_id: u32, relation_type: u8) -> FileDependency {
    FileDependency {
        mod_id,
        relation_type,
    }
}

#[test]
fn only_required_relations_become_dependencies() {
    let published = [
        relation(306_612, 3),
        relation(32_274, 1),
        relation(223_794, 2),
        relation(419_699, 4),
        relation(60_089, 5),
        relation(351_725, 6),
        relation(348_521, 3),
    ];
    let required =
        crate::desktop::content_catalog::model::Relations::curseforge(&published).required;
    assert_eq!(
        required
            .iter()
            .filter_map(|dependency| dependency.project_id.as_deref())
            .collect::<Vec<_>>(),
        ["306612", "348521"]
    );
    assert!(required.iter().all(|dependency| {
        dependency.provider == Provider::CurseForge && dependency.version_id.is_none()
    }));
}

#[test]
fn curseforge_files_carry_their_required_dependencies() {
    let versions = client_versions(vec![file(vec![relation(306_612, 3), relation(1, 2)])]);
    assert_eq!(
        versions[0].dependencies,
        [RequiredDependency {
            provider: Provider::CurseForge,
            project_id: Some("306612".into()),
            version_id: None,
        }]
    );
    assert_eq!(versions[0].loaders, ["neoforge"]);
}
